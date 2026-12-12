use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[derive(Deserialize)]
struct Job {
    url: String,
    stem: Option<String>,
    #[serde(default)]
    audio: bool,
    #[serde(default)]
    direct: bool,
    representation: Option<String>,
    #[serde(default)]
    headers: chunklark::context::Headers,
}

fn read() -> Result<Value> {
    let mut input = io::stdin().lock();
    let mut length = [0; 4];
    input.read_exact(&mut length)?;
    let size = u32::from_le_bytes(length) as usize;
    ensure!(size <= 1024 * 1024, "Invalid message length");
    let mut data = vec![0; size];
    input.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}
fn send(value: Value) -> Result<()> {
    let bytes = serde_json::to_vec(&value)?;
    let mut out = io::stdout().lock();
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(())
}
fn run() -> Result<chunklark::Outcome> {
    let job: Job = serde_json::from_value(read()?)?;
    let root = chunklark::download_dir()?;
    let paused = Arc::new(AtomicBool::new(false));
    let stop = paused.clone();
    thread::spawn(move || {
        let _ = read();
        stop.store(true, Ordering::Relaxed);
    });
    let context = chunklark::context::Context {
        headers: job.headers,
        relay: None,
    };
    let stem = job
        .stem
        .as_deref()
        .filter(|s| chunklark::valid_name(s))
        .unwrap_or("video");
    let report = |p: chunklark::Progress| {
        if send(json!({"type":"progress","done":p.done,"total":p.total,"message":p.message}))
            .is_err()
        {
            paused.store(true, Ordering::Relaxed)
        }
    };
    if job.direct && job.audio {
        let path = chunklark::direct::download(
            &job.url,
            &root,
            chunklark::direct::Output {
                name: &format!("{stem}.mp3"),
                auto_name: false,
                audio: true,
            },
            context,
            &paused,
            report,
        )?;
        return Ok(chunklark::Outcome {
            path,
            skipped: 0,
            missing: 0,
        });
    }
    chunklark::download_selected(
        &job.url,
        &root,
        stem,
        chunklark::Selection {
            representation: job.representation.as_deref(),
            audio: job.audio,
        },
        context,
        &paused,
        report,
    )
}
// Chromium derives the unpacked extension ID from its absolute UTF-16 path.
#[cfg(windows)]
fn write_manifest() -> Result<()> {
    use sha2::{Digest, Sha256};
    use std::os::windows::ffi::OsStrExt;
    let exe = std::env::current_exe()?;
    let folder = exe.parent().unwrap();
    let extension = folder.join("extension");
    ensure!(
        extension.join("manifest.json").is_file(),
        "Missing extension"
    );
    let bytes: Vec<u8> = extension
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
    let id: String = Sha256::digest(bytes)[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| char::from(b'a' + n))
        .collect();
    let manifest = json!({"name":"local.chunklark.installed","description":"Chunklark native host",
        "path":exe,"type":"stdio","allowed_origins":[format!("chrome-extension://{id}/")]});
    std::fs::write(
        folder.join("native-host.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(())
}

fn main() {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--write-manifest") {
        if write_manifest().is_err() {
            std::process::exit(1);
        }
        return;
    }
    let event = match run() {
        Ok(result) => json!({"type":"complete","path":result.path,"skipped":result.skipped}),
        Err(error) => json!({"type":"error","message":format!("{error:#}")}),
    };
    let _ = send(event);
}
