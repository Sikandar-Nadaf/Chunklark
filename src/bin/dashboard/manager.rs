use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Clone)]
struct Job {
    id: String,
    name: String,
    url: String,
    folder: PathBuf,
    direct: bool,
    #[serde(default)]
    auto_name: bool,
    #[serde(default)]
    audio: bool,
    #[serde(default)]
    representation: Option<String>,
    #[serde(default)]
    skipped: usize,
    #[serde(default)]
    missing: usize,
    state: String,
    message: String,
    done: usize,
    total: usize,
    #[serde(default)]
    lanes: Vec<chunklark::Lane>,
    #[serde(default)]
    speed: f64,
    #[serde(skip)]
    stop: Arc<AtomicBool>,
    #[serde(skip)]
    context: chunklark::context::Context,
}

pub struct Manager {
    root: PathBuf,
    folders: Vec<PathBuf>,
    jobs: Vec<Job>,
}
pub type Shared = Arc<Mutex<Manager>>;

#[cfg(windows)]
fn space(folder: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            free: *mut u64,
            total: *mut u64,
            unused: *mut u64,
        ) -> i32;
    }
    let path: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    // The UTF-16 path is NUL terminated and both buffers remain valid for this call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}
#[cfg(not(windows))]
fn space(_: &std::path::Path) -> Option<u64> {
    None
}

// Explorer interprets forward slashes as command switches. Normalize old
// history entries too, without adding a verbatim Windows path prefix.
fn explorer_path(folder: &std::path::Path) -> Result<PathBuf> {
    let path = std::path::absolute(folder)?;
    ensure!(
        path.is_dir(),
        "Download folder not found: {}",
        path.display()
    );
    Ok(path)
}

impl Manager {
    #[cfg(all(windows, feature = "desktop"))]
    pub(super) fn busy(&self) -> bool {
        self.jobs
            .iter()
            .any(|job| matches!(job.state.as_str(), "Downloading" | "Pausing"))
    }

    pub fn load() -> Result<Shared> {
        let root = chunklark::download_dir()?;
        let root = std::path::absolute(root)?;
        fs::create_dir_all(root.join(".parts"))?;
        let file = root.join(".parts/history.json");
        let mut jobs: Vec<Job> = if file.exists() {
            serde_json::from_slice(&fs::read(file)?)?
        } else {
            vec![]
        };
        for j in &mut jobs {
            if let Ok(path) = std::path::absolute(&j.folder) {
                j.folder = path;
            }
            if matches!(j.state.as_str(), "Downloading" | "Pausing") {
                j.speed = 0.;
                for lane in &mut j.lanes {
                    lane.active = 0;
                    lane.partial = 0.;
                }
                j.state = "Paused".into();
                j.message.clear();
            }
        }
        Ok(Arc::new(Mutex::new(Self {
            folders: vec![root.clone()],
            root,
            jobs,
        })))
    }
    fn persist(&self) -> Result<()> {
        let tmp = self.root.join(".parts/history.tmp");
        fs::write(&tmp, serde_json::to_vec(&self.jobs)?)?;
        fs::rename(tmp, self.root.join(".parts/history.json"))?;
        Ok(())
    }
    pub fn add_folder(&mut self, path: PathBuf) -> Result<Value> {
        ensure!(path.is_dir(), "Invalid directory");
        if !self.folders.contains(&path) {
            self.folders.push(path.clone());
        }
        Ok(json!({"folder":path}))
    }
    fn snapshot(&self) -> Value {
        let mut jobs = self.jobs.clone();
        for j in &mut jobs {
            if let Ok(path) = std::path::absolute(&j.folder) {
                j.folder = path;
            }
            j.url.clear()
        }
        json!({"root":self.root,"jobs":jobs})
    }
    fn add(&mut self, data: &Value) -> Result<()> {
        let url = Url::parse(data["url"].as_str().unwrap_or_default())?;
        ensure!(
            matches!(url.scheme(), "https" | "http")
                && url.username().is_empty()
                && url.password().is_none(),
            "Enter an HTTP or HTTPS URL"
        );
        let folder = PathBuf::from(data["folder"].as_str().unwrap_or_default());
        ensure!(
            self.folders.contains(&folder),
            "Choose a folder using Browse"
        );
        let direct = data["direct"] == true;
        let name = data["name"].as_str().unwrap_or_default().trim();
        ensure!(chunklark::valid_name(name), "Enter a valid filename");
        let audio = data["audio"] == true;
        let name = if audio {
            if name.to_ascii_lowercase().ends_with(".mp3") {
                name.to_owned()
            } else {
                format!("{name}.mp3")
            }
        } else if direct || name.to_ascii_lowercase().ends_with(".mp4") {
            name.to_owned()
        } else {
            format!("{name}.mp4")
        };
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_nanos()
            .to_string();
        self.jobs.insert(
            0,
            Job {
                id,
                name,
                audio,
                auto_name: !audio && data["autoName"] == true,
                context: super::bridge::take(
                    data["ticket"].as_str().unwrap_or_default(),
                    url.as_str(),
                ),
                url: url.to_string(),
                folder,
                direct,
                representation: data["representation"].as_str().map(str::to_owned),
                skipped: 0,
                missing: 0,
                state: "Queued".into(),
                message: String::new(),
                done: 0,
                total: 0,
                lanes: vec![],
                speed: 0.,
                stop: Arc::default(),
            },
        );
        Ok(())
    }
}

pub fn handle(shared: &Shared, data: Value) -> Result<Value> {
    let mut m = shared.lock().unwrap();
    let action = data["action"].as_str().unwrap_or_default();
    let id = data["id"].as_str().unwrap_or_default();
    match action {
        "choices" => return super::bridge::choices(data["ticket"].as_str().unwrap_or_default()),
        "list" => return Ok(m.snapshot()),
        "space" => {
            let folder = PathBuf::from(data["folder"].as_str().unwrap_or_default());
            ensure!(m.folders.contains(&folder), "Unknown folder");
            drop(m);
            return Ok(json!({"free":space(&folder)}));
        }
        "clear" => m.jobs.retain(|j| j.state != "Done"),
        "add" | "save" => {
            m.add(&data)?;
            if action == "add" {
                start(shared, &mut m.jobs[0]);
            }
        }
        _ => {
            let index = m
                .jobs
                .iter()
                .position(|j| j.id == id)
                .context("Download not found")?;
            let j = &mut m.jobs[index];
            match action {
                "pause" if j.state == "Downloading" => {
                    j.state = "Pausing".into();
                    j.stop.store(true, Ordering::Relaxed);
                }
                "resume" if matches!(j.state.as_str(), "Queued" | "Failed" | "Paused") => {
                    start(shared, j)
                }
                "remove" if !matches!(j.state.as_str(), "Downloading" | "Pausing") => {
                    m.jobs.remove(index);
                }
                "folder" => {
                    std::process::Command::new("explorer.exe")
                        .arg(explorer_path(&j.folder)?)
                        .spawn()?;
                    return Ok(json!({}));
                }
                _ => bail!("Action unavailable"),
            }
        }
    }
    m.persist()?;
    Ok(m.snapshot())
}

fn start(shared: &Shared, j: &mut Job) {
    j.state = "Downloading".into();
    j.message = "Connecting".into();
    j.speed = 0.;
    j.stop = Arc::default();
    let job = j.clone();
    let state = shared.clone();
    thread::spawn(move || {
        let clock = Mutex::new((Instant::now(), job.done));
        let report = |p: chunklark::Progress| {
            let mut manager = state.lock().unwrap();
            let Some(row) = manager.jobs.iter_mut().find(|r| r.id == job.id) else {
                return;
            };
            let mut last = clock.lock().unwrap();
            let elapsed = last.0.elapsed().as_secs_f64();
            if elapsed >= 0.5 || p.done < last.1 {
                row.speed = p.done.saturating_sub(last.1) as f64 / elapsed.max(0.01);
                *last = (Instant::now(), p.done);
            }
            row.lanes = p.lanes;
            row.done = p.done;
            row.total = p.total;
            row.message = p.message;
        };
        let stem = std::path::Path::new(&job.name)
            .file_stem()
            .unwrap()
            .to_string_lossy();
        let result = if job.direct {
            chunklark::direct::download(
                &job.url,
                &job.folder,
                chunklark::direct::Output {
                    name: &job.name,
                    auto_name: job.auto_name,
                    audio: job.audio,
                },
                job.context.clone(),
                &job.stop,
                report,
            )
            .map(|path| chunklark::Outcome {
                path,
                skipped: 0,
                missing: 0,
            })
        } else {
            chunklark::download_selected(
                &job.url,
                &job.folder,
                &stem,
                chunklark::Selection {
                    representation: job.representation.as_deref(),
                    audio: job.audio,
                },
                job.context.clone(),
                &job.stop,
                report,
            )
        };
        let mut manager = state.lock().unwrap();
        if let Some(row) = manager.jobs.iter_mut().find(|r| r.id == job.id) {
            row.speed = 0.;
            match result {
                Ok(outcome) => {
                    let path = outcome.path;
                    if let Some(parent) = path.parent() {
                        row.folder = parent.to_owned();
                    }
                    row.skipped = outcome.skipped;
                    row.missing = outcome.missing;
                    row.state = "Done".into();
                    row.name = path.file_name().unwrap().to_string_lossy().into();
                    row.done = path
                        .metadata()
                        .map(|m| m.len() as usize)
                        .unwrap_or_default();
                    row.total = row.done;
                    row.message.clear();
                    row.context = Default::default();
                    row.url.clear();
                    row.lanes.clear();
                }
                Err(_) if job.stop.load(Ordering::Relaxed) => {
                    row.state = "Paused".into();
                    row.message.clear();
                }
                Err(e) => {
                    row.state = "Failed".into();
                    row.message = format!("{e:#}");
                }
            }
        }
        if let Err(err) = manager.persist() {
            eprintln!("History: {err}")
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explorer_uses_existing_download_directory() -> Result<()> {
        let base = std::env::temp_dir().join(format!("downloader folder {}", std::process::id()));
        let actual = base.join("Downloads").join("Downloader");
        fs::create_dir_all(&actual)?;
        let legacy = base.join("Downloads/Downloader");
        assert_eq!(
            explorer_path(&legacy)?.as_os_str(),
            std::path::absolute(&base)?
                .join("Downloads")
                .join("Downloader")
                .as_os_str()
        );
        fs::remove_dir(&actual)?;
        assert!(explorer_path(&legacy).is_err());
        fs::remove_dir(base.join("Downloads"))?;
        fs::remove_dir(base)?;
        Ok(())
    }
}
