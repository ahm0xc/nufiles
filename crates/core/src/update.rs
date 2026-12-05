//! Self-updates: what a release publishes, whether it is newer than the
//! running build, and whether a downloaded archive is the one the release
//! signed.
//!
//! Every release uploads a `latest.json` manifest next to its zip. The app
//! reads it from `releases/latest/download/latest.json`, compares versions,
//! and before installing checks the zip's size, its SHA-256 and an ed25519
//! signature made with a key only the release workflow holds. A zip that
//! fails any of those is thrown away.
//!
//! The network, the download and the install live in the app; this module
//! only decides.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read as _;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::store::write_json;

/// The public half of the release signing key, base64. The secret half is
/// the `NUFILES_UPDATE_KEY` secret of the release workflow.
pub const UPDATE_PUBLIC_KEY: &str = "2rsu9WXMcIEojfNOJ/sGD3251/ZPCfeUK9gQNqNzM8s=";

/// Where the newest stable release's manifest is served. GitHub redirects
/// `latest/download` to the release marked latest, which never includes
/// drafts or prereleases.
pub const UPDATE_FEED_URL: &str =
    "https://github.com/ahm0xc/nufiles/releases/latest/download/latest.json";

/// The release page, for builds that cannot install an update themselves.
pub const RELEASES_URL: &str = "https://github.com/ahm0xc/nufiles/releases/latest";

/// How often a running app looks for a new release.
pub const CHECK_INTERVAL_SECS: i64 = 6 * 60 * 60;

const RECORD_FILE: &str = "updates.json";

/// One release, as `latest.json` describes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    /// The release notes, as written on the release.
    #[serde(default)]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pub_date: Option<String>,
    /// The release page, opened when the app cannot install in place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_url: Option<String>,
    /// A release everyone should take: the app asks every time, not once.
    #[serde(default)]
    pub critical: bool,
    /// One zip per CPU architecture, keyed like `std::env::consts::ARCH`.
    pub assets: BTreeMap<String, UpdateAsset>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAsset {
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
    /// Base64 ed25519 signature of the zip's bytes.
    pub signature: String,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let manifest: Manifest =
            serde_json::from_str(text).map_err(|error| format!("Bad update manifest: {error}"))?;
        if parse_version(&manifest.version).is_none() {
            return Err(format!(
                "Bad update manifest: “{}” is not a version",
                manifest.version
            ));
        }
        Ok(manifest)
    }

    /// The zip for this machine's architecture.
    pub fn asset(&self, arch: &str) -> Option<&UpdateAsset> {
        self.assets.get(arch)
    }

    pub fn release_url(&self) -> &str {
        self.release_url.as_deref().unwrap_or(RELEASES_URL)
    }

    /// The notes with the markdown that reads badly as plain text taken out.
    pub fn plain_notes(&self) -> String {
        plain_notes(&self.notes)
    }
}

/// `1.2.3`, with or without a leading `v`.
pub fn parse_version(text: &str) -> Option<Version> {
    let text = text.trim();
    Version::parse(text.strip_prefix('v').unwrap_or(text)).ok()
}

/// Whether `candidate` is a later release than `current`. Anything that does
/// not parse is never newer.
pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(current), Some(candidate)) => candidate > current,
        _ => false,
    }
}

/// How big a step an update is, so the UI can say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateKind {
    Major,
    Minor,
    Patch,
}

impl UpdateKind {
    pub fn between(current: &str, candidate: &str) -> Option<UpdateKind> {
        let (current, candidate) = (parse_version(current)?, parse_version(candidate)?);
        if candidate <= current {
            return None;
        }
        Some(if candidate.major != current.major {
            UpdateKind::Major
        } else if candidate.minor != current.minor {
            UpdateKind::Minor
        } else {
            UpdateKind::Patch
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            UpdateKind::Major => "Major update",
            UpdateKind::Minor => "New features",
            UpdateKind::Patch => "Bug fixes",
        }
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn decode_key(text: &str, what: &str) -> Result<[u8; 32], String> {
    BASE64
        .decode(text.trim())
        .ok()
        .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
        .ok_or_else(|| format!("The {what} is not 32 bytes of base64"))
}

/// A new secret signing key, base64, from the system's random source.
pub fn generate_secret_key() -> Result<String, String> {
    let mut seed = [0u8; 32];
    fs::File::open("/dev/urandom")
        .and_then(|mut random| random.read_exact(&mut seed))
        .map_err(|error| format!("Could not read /dev/urandom: {error}"))?;
    Ok(BASE64.encode(seed))
}

/// The public key, base64, that checks what `secret` signs.
pub fn public_key_for(secret: &str) -> Result<String, String> {
    let key = SigningKey::from_bytes(&decode_key(secret, "signing key")?);
    Ok(BASE64.encode(key.verifying_key().to_bytes()))
}

/// Signs `bytes`, giving the base64 signature a manifest carries.
pub fn sign(bytes: &[u8], secret: &str) -> Result<String, String> {
    let key = SigningKey::from_bytes(&decode_key(secret, "signing key")?);
    Ok(BASE64.encode(key.sign(bytes).to_bytes()))
}

pub fn verify_signature(bytes: &[u8], signature: &str, public_key: &str) -> Result<(), String> {
    let key = VerifyingKey::from_bytes(&decode_key(public_key, "public key")?)
        .map_err(|_| "The update public key is invalid".to_string())?;
    let signature = BASE64
        .decode(signature.trim())
        .ok()
        .and_then(|bytes| <[u8; 64]>::try_from(bytes).ok())
        .map(|bytes| Signature::from_bytes(&bytes))
        .ok_or_else(|| "The update's signature is malformed".to_string())?;
    key.verify_strict(bytes, &signature)
        .map_err(|_| "The update's signature does not match".to_string())
}

/// Checks a downloaded zip against its manifest entry: size, then hash, then
/// signature.
pub fn verify_download(bytes: &[u8], asset: &UpdateAsset, public_key: &str) -> Result<(), String> {
    if bytes.len() as u64 != asset.size {
        return Err(format!(
            "The download is {} bytes, expected {}",
            bytes.len(),
            asset.size
        ));
    }
    if !sha256_hex(bytes).eq_ignore_ascii_case(asset.sha256.trim()) {
        return Err("The download's checksum does not match".to_string());
    }
    verify_signature(bytes, &asset.signature, public_key)
}

/// Release notes as plain text: no `**`, backticks or heading marks, and
/// `[text](url)` reduced to its text.
pub fn plain_notes(notes: &str) -> String {
    let mut out = String::with_capacity(notes.len());
    for line in notes.replace("\r\n", "\n").lines() {
        let line = line.trim_end();
        let line = line.trim_start_matches('#').trim_start_matches(' ');
        let mut text = String::with_capacity(line.len());
        let mut rest = line;
        while let Some(open) = rest.find('[') {
            let after = &rest[open + 1..];
            match after.find("](").and_then(|close| {
                let end = after[close + 2..].find(')')?;
                Some((close, close + 2 + end))
            }) {
                Some((close, end)) => {
                    text.push_str(&rest[..open]);
                    text.push_str(&after[..close]);
                    rest = &after[end + 1..];
                }
                None => {
                    text.push_str(&rest[..=open]);
                    rest = after;
                }
            }
        }
        text.push_str(rest);
        let text = text.replace("**", "").replace("__", "").replace('`', "");
        let text = match text.strip_prefix("* ") {
            Some(item) => format!("• {item}"),
            None => match text.strip_prefix("- ") {
                Some(item) => format!("• {item}"),
                None => text,
            },
        };
        out.push_str(&text);
        out.push('\n');
    }
    out.trim().to_string()
}

/// What the updater remembers between launches, in `updates.json`: kept out
/// of the settings so "Reset all settings" does not forget a skipped release.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRecord {
    /// Unix seconds of the last check that reached the server.
    #[serde(default)]
    pub last_check: Option<i64>,
    /// A release the user chose to skip; newer ones are offered again.
    #[serde(default)]
    pub skipped_version: Option<String>,
    /// The last release the app put a dialog up for on its own.
    #[serde(default)]
    pub notified_version: Option<String>,
}

impl UpdateRecord {
    pub fn load(dir: &Path) -> UpdateRecord {
        fs::read_to_string(dir.join(RECORD_FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        write_json(dir, RECORD_FILE, self);
    }

    pub fn is_skipped(&self, version: &str) -> bool {
        self.skipped_version.as_deref() == Some(version)
    }

    /// Whether a check that found `manifest` should put a dialog up without
    /// being asked: once per release, never for a skipped one, and every
    /// time for a critical one.
    pub fn should_prompt(&self, manifest: &Manifest) -> bool {
        if manifest.critical {
            return true;
        }
        !self.is_skipped(&manifest.version)
            && self.notified_version.as_deref() != Some(manifest.version.as_str())
    }

    /// Whether enough time has passed since the last check, or the clock
    /// went backwards.
    pub fn due(&self, now: i64, interval: i64) -> bool {
        match self.last_check {
            None => true,
            Some(last) => now < last || now - last >= interval,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(version: &str) -> Manifest {
        Manifest {
            version: version.to_string(),
            notes: String::new(),
            pub_date: None,
            release_url: None,
            critical: false,
            assets: BTreeMap::new(),
        }
    }

    #[test]
    fn versions_compare_as_semver() {
        assert!(is_newer("0.1.1", "0.1.2"));
        assert!(is_newer("0.1.9", "0.1.10"));
        assert!(is_newer("0.1.1", "v0.2.0"));
        assert!(is_newer("0.9.0", "1.0.0"));
        assert!(is_newer("1.0.0-beta.1", "1.0.0"));
        assert!(!is_newer("0.1.2", "0.1.2"));
        assert!(!is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("1.0.0", "1.0.0-beta.2"));
        assert!(!is_newer("0.1.1", "latest"));
        assert!(!is_newer("garbage", "1.0.0"));
    }

    #[test]
    fn update_kind_names_the_step() {
        assert_eq!(
            UpdateKind::between("0.1.1", "0.1.2"),
            Some(UpdateKind::Patch)
        );
        assert_eq!(
            UpdateKind::between("0.1.1", "0.2.0"),
            Some(UpdateKind::Minor)
        );
        assert_eq!(
            UpdateKind::between("0.9.3", "1.0.0"),
            Some(UpdateKind::Major)
        );
        assert_eq!(UpdateKind::between("0.2.0", "0.1.0"), None);
    }

    #[test]
    fn manifest_parses_and_rejects_bad_versions() {
        let text = r#"{
            "version": "0.1.2",
            "notes": "Fixes",
            "assets": {
                "aarch64": { "url": "https://x/z.zip", "size": 3, "sha256": "ab", "signature": "cd" }
            }
        }"#;
        let parsed = Manifest::parse(text).unwrap();
        assert_eq!(parsed.version, "0.1.2");
        assert!(!parsed.critical);
        assert_eq!(parsed.asset("aarch64").unwrap().size, 3);
        assert!(parsed.asset("x86_64").is_none());
        assert_eq!(parsed.release_url(), RELEASES_URL);

        assert!(Manifest::parse(r#"{"version": "soon", "assets": {}}"#).is_err());
        assert!(Manifest::parse("not json").is_err());
    }

    #[test]
    fn signed_downloads_verify_and_tampered_ones_do_not() {
        let secret = generate_secret_key().unwrap();
        let public = public_key_for(&secret).unwrap();
        let zip = b"pretend this is a zip".to_vec();
        let asset = UpdateAsset {
            url: String::new(),
            size: zip.len() as u64,
            sha256: sha256_hex(&zip),
            signature: sign(&zip, &secret).unwrap(),
        };

        assert_eq!(verify_download(&zip, &asset, &public), Ok(()));

        let mut tampered = zip.clone();
        tampered[0] ^= 1;
        assert!(verify_download(&tampered, &asset, &public).is_err());

        // A matching hash is not enough: the signature must come from our key.
        let other = public_key_for(&generate_secret_key().unwrap()).unwrap();
        assert!(verify_download(&zip, &asset, &other).is_err());

        let short = UpdateAsset {
            size: 1,
            ..asset.clone()
        };
        assert!(verify_download(&zip, &short, &public).is_err());
    }

    #[test]
    fn the_embedded_public_key_is_valid() {
        let bytes = decode_key(UPDATE_PUBLIC_KEY, "public key").unwrap();
        assert!(VerifyingKey::from_bytes(&bytes).is_ok());
    }

    #[test]
    fn prompts_once_per_release_unless_critical() {
        let mut record = UpdateRecord::default();
        let release = manifest("0.1.2");
        assert!(record.should_prompt(&release));

        record.notified_version = Some("0.1.2".into());
        assert!(!record.should_prompt(&release));
        assert!(record.should_prompt(&manifest("0.1.3")));

        record.skipped_version = Some("0.1.3".into());
        assert!(!record.should_prompt(&manifest("0.1.3")));

        let critical = Manifest {
            critical: true,
            ..manifest("0.1.3")
        };
        assert!(record.should_prompt(&critical));
    }

    #[test]
    fn checks_are_due_after_the_interval() {
        let mut record = UpdateRecord::default();
        assert!(record.due(1_000, 100));
        record.last_check = Some(1_000);
        assert!(!record.due(1_050, 100));
        assert!(record.due(1_100, 100));
        assert!(record.due(900, 100));
    }

    #[test]
    fn record_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let record = UpdateRecord {
            last_check: Some(42),
            skipped_version: Some("0.2.0".into()),
            notified_version: None,
        };
        record.save(dir.path());
        assert_eq!(UpdateRecord::load(dir.path()), record);
        assert_eq!(
            UpdateRecord::load(&dir.path().join("missing")),
            UpdateRecord::default()
        );
    }

    #[test]
    fn notes_lose_their_markdown() {
        let notes = "## What's new\r\n\r\n- Adds **settings** (`⌘,`)\n* See [the docs](https://x.y) for more\nA [bracket without link";
        assert_eq!(
            plain_notes(notes),
            "What's new\n\n• Adds settings (⌘,)\n• See the docs for more\nA [bracket without link"
        );
    }
}
