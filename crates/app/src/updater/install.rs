//! Swapping a downloaded NuFiles.app in for the running one.
//!
//! macOS lets a running app's bundle be renamed: the process keeps the files
//! it has open. So the install renames the old bundle aside, moves the new one
//! into its place, deletes the old one, and relaunches from the same path.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const BUNDLE_ID: &str = "me.ahm0xc.nufiles";

/// The `.app` this process runs from, if it runs from one.
pub fn current_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    // …/NuFiles.app/Contents/MacOS/nufiles
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

fn writable(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a valid NUL-terminated string for the call's duration.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

/// The bundle an update would replace, or why it cannot be replaced.
pub fn install_target() -> Result<PathBuf, String> {
    let bundle = current_bundle()
        .ok_or_else(|| "This copy of NuFiles is not running from an app bundle".to_string())?;
    // Gatekeeper runs a quarantined app that was never moved from a random,
    // read-only folder.
    if bundle.to_string_lossy().contains("/AppTranslocation/") {
        return Err("Move NuFiles to your Applications folder to update it in place".to_string());
    }
    let parent = bundle
        .parent()
        .ok_or_else(|| "NuFiles has no enclosing folder".to_string())?;
    if !writable(parent) || !writable(&bundle) {
        return Err(format!(
            "NuFiles cannot write to {}",
            nufiles_core::display_path(parent, dirs::home_dir().as_deref())
        ));
    }
    Ok(bundle)
}

fn run(program: &str, args: &[&std::ffi::OsStr]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("{program}: {}", stderr.trim()))
    }
}

fn plist_value(app: &Path, key: &str) -> Result<String, String> {
    let plist = app.join("Contents/Info.plist");
    run(
        "/usr/bin/plutil",
        &[
            "-extract".as_ref(),
            key.as_ref(),
            "raw".as_ref(),
            "-o".as_ref(),
            "-".as_ref(),
            plist.as_os_str(),
        ],
    )
}

/// Unpacks a verified zip into `dir` and checks that what came out is
/// NuFiles at `version`, intact. Returns the unpacked `.app`.
pub fn stage(zip: &Path, dir: &Path, version: &str) -> Result<PathBuf, String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    // ditto keeps the bundle's symlinks, permissions and signature intact.
    run(
        "/usr/bin/ditto",
        &[
            "-x".as_ref(),
            "-k".as_ref(),
            zip.as_os_str(),
            dir.as_os_str(),
        ],
    )
    .map_err(|error| format!("Could not unpack the update: {error}"))?;

    let app = std::fs::read_dir(dir)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .ok_or_else(|| "The update has no app in it".to_string())?;

    let id = plist_value(&app, "CFBundleIdentifier")?;
    if id != BUNDLE_ID {
        return Err(format!("The update is for another app ({id})"));
    }
    let found = plist_value(&app, "CFBundleShortVersionString")?;
    if found != version {
        return Err(format!("The update says it is {found}, expected {version}"));
    }
    run(
        "/usr/bin/codesign",
        &["--verify".as_ref(), "--deep".as_ref(), app.as_os_str()],
    )
    .map_err(|error| format!("The update's code signature is broken: {error}"))?;

    Ok(app)
}

/// Puts the staged `app` where `target` is, keeping the old bundle until
/// the new one is in place so a failure leaves NuFiles as it was.
pub fn replace(app: &Path, target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "NuFiles has no enclosing folder".to_string())?;
    let pid = std::process::id();
    let incoming = parent.join(format!(".NuFiles-update-{pid}.app"));
    let outgoing = parent.join(format!(".NuFiles-old-{pid}.app"));
    let _ = std::fs::remove_dir_all(&incoming);
    let _ = std::fs::remove_dir_all(&outgoing);

    // Copy next to the target first: the cache may be on another volume,
    // and a rename within one folder cannot half-happen.
    run("/usr/bin/ditto", &[app.as_os_str(), incoming.as_os_str()])
        .map_err(|error| format!("Could not copy the update into place: {error}"))?;

    if let Err(error) = std::fs::rename(target, &outgoing) {
        let _ = std::fs::remove_dir_all(&incoming);
        return Err(format!("Could not move the old NuFiles aside: {error}"));
    }
    if let Err(error) = std::fs::rename(&incoming, target) {
        let _ = std::fs::rename(&outgoing, target);
        let _ = std::fs::remove_dir_all(&incoming);
        return Err(format!("Could not move the update into place: {error}"));
    }

    let _ = std::fs::remove_dir_all(&outgoing);
    let _ = std::fs::remove_dir_all(app.parent().unwrap_or(app));
    // Downloaded by NuFiles itself, the bundle should carry no quarantine,
    // but clear it in case: it would bring back the first-launch warning.
    let _ = run(
        "/usr/bin/xattr",
        &[
            "-dr".as_ref(),
            "com.apple.quarantine".as_ref(),
            target.as_os_str(),
        ],
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_swaps_the_bundle_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("NuFiles.app");
        std::fs::create_dir_all(target.join("Contents")).unwrap();
        std::fs::write(target.join("Contents/old"), "old").unwrap();

        let staged = dir.path().join("cache/staged/NuFiles.app");
        std::fs::create_dir_all(staged.join("Contents")).unwrap();
        std::fs::write(staged.join("Contents/new"), "new").unwrap();

        replace(&staged, &target).unwrap();

        assert!(target.join("Contents/new").exists());
        assert!(!target.join("Contents/old").exists());
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(leftovers.len(), 2, "{leftovers:?}");
        assert!(!dir.path().join("cache/staged").exists());
    }
}
