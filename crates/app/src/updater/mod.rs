//! Keeps NuFiles up to date from GitHub Releases.
//!
//! Shortly after launch, and every few hours after, the updater reads the
//! latest release's `latest.json`. When it names a newer version the footer
//! says so, the zip is fetched in the background (unless that is turned off),
//! checked against its signature, unpacked and set aside. Relaunching swaps
//! the new bundle in for the running one; quitting does the same, so the next
//! launch is already up to date.
//!
//! The decisions (versions, signatures, when to ask) are in
//! `nufiles_core::update`; this module does the network, the files and the
//! timing, and keeps the state every window draws from as a GPUI global.

mod install;

use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::StreamExt as _;
use gpui::{App, AsyncApp, BorrowAppContext as _, Global, Task};
use nufiles_core::{
    CHECK_INTERVAL_SECS, Manifest, Store, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY, UpdateKind,
    UpdateRecord, is_newer, verify_download,
};

use crate::settings;

/// The first check waits for the window to settle.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(8);
/// How often the loop wakes to see whether a check is due.
const TICK: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug)]
pub enum Status {
    /// Nothing known yet.
    Idle,
    /// A check the user asked for is running.
    Checking,
    UpToDate,
    Available(Manifest),
    Downloading {
        manifest: Manifest,
        received: u64,
        total: u64,
    },
    /// Downloaded, verified and unpacked at `app`, waiting for a relaunch.
    Ready {
        manifest: Manifest,
        app: PathBuf,
    },
    Installing(Manifest),
    Failed(String),
}

impl Status {
    pub fn manifest(&self) -> Option<&Manifest> {
        match self {
            Status::Available(manifest)
            | Status::Downloading { manifest, .. }
            | Status::Ready { manifest, .. }
            | Status::Installing(manifest) => Some(manifest),
            _ => None,
        }
    }

    /// Download progress, 0–100.
    pub fn percent(&self) -> Option<u64> {
        match self {
            Status::Downloading {
                received, total, ..
            } => Some(if *total == 0 {
                0
            } else {
                (received * 100 / total).min(100)
            }),
            _ => None,
        }
    }
}

pub struct Updater {
    status: Status,
    record: UpdateRecord,
    dir: PathBuf,
    current: String,
    feed: String,
    /// The bundle an update replaces, or why this copy cannot replace itself.
    target: Result<PathBuf, String>,
    /// Bumped whenever a window should put the update dialog up.
    prompt: u64,
    /// The user pressed Install while the download was still running.
    install_when_ready: bool,
    work: Option<Task<()>>,
    _schedule: Option<Task<()>>,
}

impl Global for Updater {}

/// This build's version; `NUFILES_FAKE_VERSION` pretends to be another, to
/// try the update flow against a real release.
fn current_version() -> String {
    std::env::var("NUFILES_FAKE_VERSION")
        .ok()
        .filter(|version| nufiles_core::parse_version(version).is_some())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

pub fn init(cx: &mut App) {
    let feed = std::env::var("NUFILES_UPDATE_FEED").ok();
    let target = install::install_target();
    // A `cargo run` build checks only when asked to, or when pointed at a feed.
    let automatic = install::current_bundle().is_some()
        || feed.is_some()
        || std::env::var_os("NUFILES_FAKE_VERSION").is_some();
    let dir = Store::default_dir();

    cx.set_global(Updater {
        status: Status::Idle,
        record: UpdateRecord::load(&dir),
        dir,
        current: current_version(),
        feed: feed.unwrap_or_else(|| UPDATE_FEED_URL.to_string()),
        target,
        prompt: 0,
        install_when_ready: false,
        work: None,
        _schedule: None,
    });

    if automatic {
        let schedule = cx.spawn(async move |cx: &mut AsyncApp| {
            cx.background_executor().timer(FIRST_CHECK_DELAY).await;
            let mut first = true;
            loop {
                cx.update(|cx| {
                    let due = first
                        || cx
                            .global::<Updater>()
                            .record
                            .due(now(), CHECK_INTERVAL_SECS);
                    if settings::get(cx).check_for_updates && due {
                        check(false, cx);
                    }
                });
                first = false;
                cx.background_executor().timer(TICK).await;
            }
        });
        cx.global_mut::<Updater>()._schedule = Some(schedule);
    }

    // A downloaded update goes in as the app quits, so the next launch is new.
    cx.on_app_quit(|cx| {
        let updater = cx.global::<Updater>();
        if let (Status::Ready { app, .. }, Ok(target)) = (&updater.status, &updater.target)
            && settings::get(cx).download_updates
        {
            match install::replace(app, target) {
                Ok(()) => {
                    let _ = std::fs::remove_dir_all(updates_dir());
                }
                Err(error) => {
                    log::error!("nufiles: could not install the update on quit: {error}");
                }
            }
        }
        async {}
    })
    .detach();
}

pub fn get(cx: &App) -> &Updater {
    cx.global::<Updater>()
}

impl Updater {
    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn current_version(&self) -> &str {
        &self.current
    }

    pub fn prompt(&self) -> u64 {
        self.prompt
    }

    pub fn install_when_ready(&self) -> bool {
        self.install_when_ready
    }

    /// Why this copy cannot install an update itself, if it cannot.
    pub fn install_blocker(&self) -> Option<&str> {
        self.target.as_ref().err().map(String::as_str)
    }

    pub fn kind(&self) -> Option<UpdateKind> {
        UpdateKind::between(&self.current, &self.status.manifest()?.version)
    }

    pub fn last_check(&self) -> Option<i64> {
        self.record.last_check
    }
}

fn set_status(status: Status, cx: &mut App) {
    cx.update_global::<Updater, _>(|updater, _| updater.status = status);
}

fn request_prompt(cx: &mut App) {
    cx.update_global::<Updater, _>(|updater, _| {
        updater.prompt += 1;
        if let Some(manifest) = updater.status.manifest() {
            updater.record.notified_version = Some(manifest.version.clone());
            updater.record.save(&updater.dir);
        }
    });
}

/// "Check for Updates…": shows what is already known, or looks.
pub fn check_now(cx: &mut App) {
    match get(cx).status {
        Status::Available(_)
        | Status::Downloading { .. }
        | Status::Ready { .. }
        | Status::Installing(_)
        | Status::Checking => request_prompt(cx),
        _ => {
            check(true, cx);
            request_prompt(cx);
        }
    }
}

/// Reads the feed. A check the user asked for reports failures and up-to-date
/// results; a scheduled one stays quiet unless there is something new.
pub fn check(manual: bool, cx: &mut App) {
    let updater = get(cx);
    if matches!(
        updater.status,
        Status::Checking
            | Status::Downloading { .. }
            | Status::Ready { .. }
            | Status::Installing(_)
    ) {
        return;
    }
    let feed = updater.feed.clone();
    if manual {
        set_status(Status::Checking, cx);
    }

    let task = cx.spawn(async move |cx: &mut AsyncApp| {
        let result = cx
            .background_executor()
            .spawn(async move { fetch_manifest(&feed) })
            .await;
        cx.update(|cx| finish_check(result, manual, cx));
    });
    cx.global_mut::<Updater>().work = Some(task);
}

fn finish_check(result: Result<Manifest, String>, manual: bool, cx: &mut App) {
    let manifest = match result {
        Ok(manifest) => manifest,
        Err(error) => {
            log::warn!("nufiles: update check failed: {error}");
            if manual {
                set_status(Status::Failed(error), cx);
            }
            return;
        }
    };

    cx.update_global::<Updater, _>(|updater, _| {
        updater.record.last_check = Some(now());
        updater.record.save(&updater.dir);
    });

    let updater = get(cx);
    let newer = is_newer(&updater.current, &manifest.version)
        && manifest.asset(std::env::consts::ARCH).is_some();
    let skipped = updater.record.is_skipped(&manifest.version) && !manifest.critical;

    if !newer || (skipped && !manual) {
        set_status(Status::UpToDate, cx);
        return;
    }

    let should_prompt = manual || updater.record.should_prompt(&manifest);
    let download = settings::get(cx).download_updates && updater.target.is_ok();
    set_status(Status::Available(manifest.clone()), cx);

    if download {
        // The dialog waits for the download unless the user is watching.
        download_update(manifest, cx);
        if manual {
            request_prompt(cx);
        }
    } else if should_prompt {
        request_prompt(cx);
    }
}

fn fetch_manifest(feed: &str) -> Result<Manifest, String> {
    let text = String::from_utf8(read_url(feed, 1 << 20, &mut |_, _| {})?)
        .map_err(|_| "The update manifest is not text".to_string())?;
    Manifest::parse(&text)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .user_agent(format!("NuFiles/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// The bytes at `url` (`https://`, or `file://` and plain paths for trying
/// a local feed), reporting `(received, total)` as they arrive.
fn read_url(url: &str, limit: u64, progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<u8>, String> {
    if let Some(path) = url
        .strip_prefix("file://")
        .or(url.starts_with('/').then_some(url))
    {
        let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        progress(bytes.len() as u64, bytes.len() as u64);
        return Ok(bytes);
    }

    let response = agent()
        .get(url)
        .call()
        .map_err(|error| format!("Could not reach the update server: {error}"))?;
    let total = response.body().content_length().unwrap_or(0);
    if total > limit {
        return Err("The update is larger than expected".to_string());
    }
    let mut reader = response.into_body().into_reader();
    let mut bytes = Vec::with_capacity(total as usize);
    let mut buffer = vec![0u8; 64 * 1024];
    let mut last = 0;
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("The download stopped: {error}"))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if bytes.len() as u64 > limit {
            return Err("The update is larger than expected".to_string());
        }
        // Report every 256 KiB, not every packet.
        if bytes.len() - last >= 256 * 1024 {
            last = bytes.len();
            progress(bytes.len() as u64, total);
        }
    }
    progress(bytes.len() as u64, total.max(bytes.len() as u64));
    Ok(bytes)
}

fn updates_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("me.ahm0xc.nufiles")
        .join("updates")
}

/// Fetches, verifies and unpacks `manifest`'s zip, leaving the status at
/// `Ready` (or `Failed`, if the user had asked to install).
fn download_update(manifest: Manifest, cx: &mut App) {
    let Some(asset) = manifest.asset(std::env::consts::ARCH).cloned() else {
        return;
    };
    set_status(
        Status::Downloading {
            manifest: manifest.clone(),
            received: 0,
            total: asset.size,
        },
        cx,
    );

    let (sender, mut progress) = futures::channel::mpsc::unbounded::<(u64, u64)>();
    let version = manifest.version.clone();
    let job = cx.background_executor().spawn(async move {
        let dir = updates_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;

        let limit = asset.size.saturating_add(1);
        let bytes = read_url(&asset.url, limit, &mut |received, total| {
            let _ = sender.unbounded_send((received, total));
        })?;
        verify_download(&bytes, &asset, UPDATE_PUBLIC_KEY)?;

        let zip = dir.join(format!("NuFiles-{version}.zip"));
        std::fs::File::create(&zip)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|error| format!("Could not save the update: {error}"))?;
        install::stage(&zip, &dir.join("staged"), &version)
    });

    let task = cx.spawn(async move |cx: &mut AsyncApp| {
        let watch = async {
            while let Some((received, total)) = progress.next().await {
                cx.update(|cx| {
                    cx.update_global::<Updater, _>(|updater, _| {
                        if let Status::Downloading {
                            received: r,
                            total: t,
                            ..
                        } = &mut updater.status
                        {
                            *r = received;
                            *t = total.max(*t);
                        }
                    })
                });
            }
        };
        let (result, ()) = futures::join!(job, watch);
        cx.update(|cx| finish_download(manifest, result, cx));
    });
    cx.global_mut::<Updater>().work = Some(task);
}

fn finish_download(manifest: Manifest, result: Result<PathBuf, String>, cx: &mut App) {
    let wanted = std::mem::take(&mut cx.global_mut::<Updater>().install_when_ready);
    match result {
        Ok(app) => {
            let should_prompt = get(cx).record.should_prompt(&manifest);
            set_status(Status::Ready { manifest, app }, cx);
            if wanted {
                install(cx);
            } else if should_prompt {
                request_prompt(cx);
            }
        }
        Err(error) => {
            log::warn!("nufiles: update download failed: {error}");
            if wanted {
                set_status(Status::Failed(error), cx);
            } else {
                // Offered again; the download is retried from the dialog.
                set_status(Status::Available(manifest), cx);
            }
        }
    }
}

/// The dialog's main button: relaunch into a downloaded update, start the
/// download, or send the user to the release page when this copy cannot
/// replace itself.
pub fn install(cx: &mut App) {
    let updater = get(cx);
    let target = updater.target.clone();
    match updater.status.clone() {
        Status::Ready { manifest, app } => {
            let Ok(target) = target else {
                open_release_page(cx);
                return;
            };
            set_status(Status::Installing(manifest.clone()), cx);
            match install::replace(&app, &target) {
                Ok(()) => {
                    let _ = std::fs::remove_dir_all(updates_dir());
                    cx.set_restart_path(target);
                    cx.restart();
                }
                Err(error) => {
                    log::error!("nufiles: could not install the update: {error}");
                    set_status(Status::Failed(error), cx);
                }
            }
        }
        Status::Available(manifest) => {
            if target.is_err() {
                open_release_page(cx);
                return;
            }
            cx.global_mut::<Updater>().install_when_ready = true;
            download_update(manifest, cx);
        }
        Status::Downloading { .. } => {
            cx.update_global::<Updater, _>(|updater, _| updater.install_when_ready = true);
        }
        _ => {}
    }
}

pub fn open_release_page(cx: &mut App) {
    let url = get(cx)
        .status
        .manifest()
        .map(|manifest| manifest.release_url().to_string())
        .unwrap_or_else(|| nufiles_core::RELEASES_URL.to_string());
    cx.open_url(&url);
}

/// "Skip This Version": forgets this release until a newer one comes out.
pub fn skip(cx: &mut App) {
    let Some(version) = get(cx)
        .status
        .manifest()
        .map(|manifest| manifest.version.clone())
    else {
        return;
    };
    cx.update_global::<Updater, _>(|updater, _| {
        updater.record.skipped_version = Some(version);
        updater.record.save(&updater.dir);
        updater.install_when_ready = false;
        updater.work = None;
        updater.status = Status::UpToDate;
    });
    let _ = std::fs::remove_dir_all(updates_dir());
}

/// Clears a failure or an up-to-date note once its dialog is closed, so the
/// next "Check for Updates…" starts fresh.
pub fn dismiss(cx: &mut App) {
    if matches!(get(cx).status, Status::Failed(_)) {
        set_status(Status::Idle, cx);
    }
}

/// "3 minutes ago", for the settings window.
pub fn describe_last_check(last: Option<i64>) -> String {
    let Some(last) = last else {
        return "Never checked".to_string();
    };
    let elapsed = (now() - last).max(0);
    match elapsed {
        0..60 => "Checked just now".to_string(),
        60..3600 => format!("Checked {} min ago", elapsed / 60),
        3600..86_400 => format!("Checked {} h ago", elapsed / 3600),
        _ => format!("Checked {} days ago", elapsed / 86_400),
    }
}
