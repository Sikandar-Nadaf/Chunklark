pub mod context;
mod dash;
pub mod direct;
mod http;
mod media;
mod playlist;
mod progress;
mod queue;
mod ranges;
pub use progress::Lane;
mod storage;
pub use storage::valid_name;

use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use storage::Cache;

/// Keep existing queues and resumable data in place across the rename.
pub fn download_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("CHUNKLARK_DIR")
        .or_else(|| std::env::var_os("FETCHLY_DIR"))
        .or_else(|| std::env::var_os("DOWNLOADER_DIR"))
    {
        return Ok(dir.into());
    }
    let downloads = PathBuf::from(std::env::var_os("USERPROFILE").context("Missing profile")?)
        .join("Downloads");
    for name in ["Chunklark", "Downloader", "Fetchly"] {
        let folder = downloads.join(name);
        if folder.join(".parts").is_dir() {
            return Ok(folder);
        }
    }
    Ok(downloads.join("Chunklark"))
}

pub struct Progress {
    pub lanes: Vec<Lane>,
    pub done: usize,
    pub total: usize,
    pub message: String,
}

pub fn download(
    source: &str,
    root: &Path,
    cancel: &AtomicBool,
    report: impl Fn(Progress) + Sync,
) -> Result<PathBuf> {
    download_named(source, root, "video", cancel, report)
}

pub fn download_named(
    source: &str,
    root: &Path,
    stem: &str,
    cancel: &AtomicBool,
    report: impl Fn(Progress) + Sync,
) -> Result<PathBuf> {
    Ok(download_selected(
        source,
        root,
        stem,
        Selection::default(),
        context::Context::default(),
        cancel,
        report,
    )?
    .path)
}

#[derive(Default, Clone, Copy)]
pub struct Selection<'a> {
    pub representation: Option<&'a str>,
    pub audio: bool,
}
pub struct Outcome {
    pub path: PathBuf,
    pub skipped: usize,
    pub missing: usize,
}

pub fn download_selected(
    source: &str,
    root: &Path,
    stem: &str,
    selection: Selection,
    context: context::Context,
    cancel: &AtomicBool,
    report: impl Fn(Progress) + Sync,
) -> Result<Outcome> {
    let mut missing = 0;
    let skipped = Mutex::new(std::collections::HashSet::new());
    let source = Url::parse(source)?;
    let client = context::Session::new(source.clone(), context, Duration::from_secs(60))?;
    let mut plan = playlist::load(&client, &source, selection).context("Playlist unavailable")?;
    let cache = Cache::open(root, source.as_str(), &plan)?;
    let total = plan.parts.len();
    let mut pending: Vec<_> = (0..total).filter(|&i| !cache.has(i)).collect();
    let tracker = Mutex::new(progress::Tracker::new(total, &pending));
    let running = || !cancel.load(Ordering::Relaxed);
    let emit = |t: &progress::Tracker, message: String| {
        report(Progress {
            done: t.done,
            lanes: t.lanes.clone(),
            total,
            message,
        })
    };
    let notify = |message| emit(&tracker.lock().unwrap(), message);
    notify("Downloading".into());
    for round in 0..=4 {
        if pending.is_empty() {
            break;
        }
        if round > 0 {
            notify(format!(
                "Retry {round}/4 for {} missing parts",
                pending.len()
            ));
            for _ in 0..(5 << round) {
                ensure!(running(), "Paused");
                thread::sleep(Duration::from_millis(100));
            }
            if let Ok(fresh) = playlist::load(&client, &source, selection)
                && fresh.format == plan.format
                && fresh.parts.len() == total
                && fresh
                    .parts
                    .iter()
                    .zip(&plan.parts)
                    .all(|(a, b)| a.path() == b.path())
            {
                plan = fresh;
            }
        }
        let failed = queue::run(pending, running, |i| {
            {
                let mut t = tracker.lock().unwrap();
                t.begin(i, round > 0);
                emit(&t, "Downloading".into());
            }
            let result = http::get_tracked(&client, &plan.parts[i], 64 * 1024 * 1024, |fraction| {
                let mut t = tracker.lock().unwrap();
                t.received(i, fraction);
                emit(&t, "Downloading".into());
            })
            .and_then(|(_, bytes)| {
                // A missing MP4 initialization segment cannot be skipped.
                if (i > 0 || plan.format == playlist::Format::Ts) && media::placeholder(&bytes) {
                    skipped.lock().unwrap().insert(i);
                    return Ok(());
                }
                cache.store(i, media::validate(&bytes, plan.format, i)?)
            });
            let mut t = tracker.lock().unwrap();
            t.finish(i, result.is_ok());
            emit(&t, "Downloading".into());
            result
        });
        ensure!(running(), "Paused");

        if round == 4 && !failed.is_empty() {
            // Never skip a required initialization segment, access failure,
            // transport error, or disk error.
            let mut omitted = skipped.lock().unwrap();
            for (i, error) in &failed {
                let status = error
                    .downcast_ref::<reqwest::Error>()
                    .and_then(|e| e.status());
                if (plan.format == playlist::Format::Mp4 && *i == 0)
                    || !matches!(
                        status,
                        Some(reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::GONE)
                    )
                {
                    bail!(
                        "{} missing parts. Part {} failed ({error}). Start the same stream again to resume",
                        failed.len(),
                        i + 1
                    )
                }
                omitted.insert(*i);
            }
            missing = failed.len();
            break;
        }
        pending = failed.into_iter().map(|(i, _)| i).collect();
    }
    ensure!(running(), "Paused");
    let ext = if selection.audio { "mp3" } else { "mp4" };
    notify(format!("Preparing {} with FFmpeg", ext.to_uppercase()));
    let skipped = skipped.into_inner().unwrap();
    ensure!(
        total - skipped.len() > usize::from(plan.format == playlist::Format::Mp4),
        "No playable media parts were received"
    );
    let output = if missing > 0 {
        format!("{stem}.partial")
    } else {
        stem.to_owned()
    };
    let path = cache.finish(root, &output, ext, total, &skipped, |raw, temp| {
        media::convert(
            raw,
            temp,
            Some(plan.format),
            !skipped.is_empty(),
            selection.audio,
        )
    })?;
    Ok(Outcome {
        path,
        skipped: skipped.len(),
        missing,
    })
}
