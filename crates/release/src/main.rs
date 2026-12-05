//! Release tooling for NuFiles' self-updates.
//!
//! ```text
//! nufiles-release keygen
//!     Prints a new signing key pair. The secret goes in the release
//!     workflow's NUFILES_UPDATE_KEY secret, the public key in
//!     crates/core/src/update.rs (UPDATE_PUBLIC_KEY).
//!
//! nufiles-release manifest --version 0.1.2 --zip NuFiles-0.1.2.zip \
//!     --url https://…/NuFiles-0.1.2.zip [--arch aarch64] [--notes-file notes.md]
//!     [--release-url https://…] [--critical] [--out latest.json]
//!     Signs the zip with NUFILES_UPDATE_KEY and writes (or adds this
//!     architecture to) the manifest.
//!
//! nufiles-release verify --manifest latest.json --zip NuFiles-0.1.2.zip [--arch aarch64]
//!     Checks a zip against a manifest the way the app will.
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use nufiles_core::{
    Manifest, UPDATE_PUBLIC_KEY, UpdateAsset, generate_secret_key, parse_version, public_key_for,
    sha256_hex, sign, verify_download,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") => keygen(),
        Some("manifest") => manifest(&Flags::parse(&args[1..])),
        Some("verify") => verify(&Flags::parse(&args[1..])),
        _ => Err("usage: nufiles-release <keygen | manifest | verify> [flags]".to_string()),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nufiles-release: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `--name value` pairs and bare `--switch`es.
struct Flags(BTreeMap<String, Option<String>>);

impl Flags {
    fn parse(args: &[String]) -> Flags {
        let mut map = BTreeMap::new();
        let mut iter = args.iter().peekable();
        while let Some(arg) = iter.next() {
            if let Some(name) = arg.strip_prefix("--") {
                let value = iter.next_if(|next| !next.starts_with("--")).cloned();
                map.insert(name.to_string(), value);
            }
        }
        Flags(map)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(|value| value.as_deref())
    }

    fn require(&self, name: &str) -> Result<&str, String> {
        self.get(name)
            .ok_or_else(|| format!("--{name} is required"))
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
}

fn keygen() -> Result<(), String> {
    let secret = generate_secret_key()?;
    let public = public_key_for(&secret)?;
    println!("secret (NUFILES_UPDATE_KEY, keep private): {secret}");
    println!("public (UPDATE_PUBLIC_KEY):                {public}");
    Ok(())
}

fn manifest(flags: &Flags) -> Result<(), String> {
    let version = flags.require("version")?;
    let version = version.strip_prefix('v').unwrap_or(version);
    if parse_version(version).is_none() {
        return Err(format!("“{version}” is not a version"));
    }
    let zip_path = PathBuf::from(flags.require("zip")?);
    let url = flags.require("url")?;
    let arch = flags.get("arch").unwrap_or(std::env::consts::ARCH);
    let out = PathBuf::from(flags.get("out").unwrap_or("latest.json"));

    let secret = std::env::var("NUFILES_UPDATE_KEY")
        .map_err(|_| "NUFILES_UPDATE_KEY is not set".to_string())?;
    // A key that does not match the one built into the app would ship
    // updates no installed copy accepts.
    if public_key_for(&secret)? != UPDATE_PUBLIC_KEY {
        return Err(
            "NUFILES_UPDATE_KEY does not match UPDATE_PUBLIC_KEY in crates/core/src/update.rs"
                .to_string(),
        );
    }

    let zip = fs::read(&zip_path).map_err(|error| format!("{}: {error}", zip_path.display()))?;
    let asset = UpdateAsset {
        url: url.to_string(),
        size: zip.len() as u64,
        sha256: sha256_hex(&zip),
        signature: sign(&zip, &secret)?,
    };
    verify_download(&zip, &asset, UPDATE_PUBLIC_KEY)?;

    let notes = match flags.get("notes-file") {
        Some(path) => fs::read_to_string(path)
            .map_err(|error| format!("{path}: {error}"))?
            .trim()
            .to_string(),
        None => String::new(),
    };

    // Adding a second architecture keeps the first.
    let mut assets = fs::read_to_string(&out)
        .ok()
        .and_then(|text| Manifest::parse(&text).ok())
        .filter(|existing| existing.version == version)
        .map(|existing| existing.assets)
        .unwrap_or_default();
    assets.insert(arch.to_string(), asset);

    let manifest = Manifest {
        version: version.to_string(),
        notes,
        pub_date: flags
            .get("date")
            .map(str::to_string)
            .or_else(|| Some(now_rfc3339())),
        release_url: flags.get("release-url").map(str::to_string),
        critical: flags.has("critical"),
        assets,
    };

    let mut text = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    text.push('\n');
    fs::write(&out, text).map_err(|error| format!("{}: {error}", out.display()))?;
    println!("wrote {} for {version} ({arch})", out.display());
    Ok(())
}

fn verify(flags: &Flags) -> Result<(), String> {
    let manifest_path = flags.require("manifest")?;
    let text =
        fs::read_to_string(manifest_path).map_err(|error| format!("{manifest_path}: {error}"))?;
    let manifest = Manifest::parse(&text)?;
    let arch = flags.get("arch").unwrap_or(std::env::consts::ARCH);
    let asset = manifest
        .asset(arch)
        .ok_or_else(|| format!("the manifest has no {arch} build"))?;
    let zip_path = flags.require("zip")?;
    let zip = fs::read(zip_path).map_err(|error| format!("{zip_path}: {error}"))?;
    verify_download(&zip, asset, UPDATE_PUBLIC_KEY)?;
    println!("{zip_path}: ok ({} {arch})", manifest.version);
    Ok(())
}

/// The current UTC time as `2026-12-04T17:03:00Z`, without a date crate.
fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}
