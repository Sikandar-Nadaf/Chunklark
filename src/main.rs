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
    headers: fetchly::context::Headers,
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
fn run() -> Result<fetchly::Outcome> {
    let job: Job = serde_json::from_value(read()?)?;
    let root = fetchly::download_dir()?;
    let paused = Arc::new(AtomicBool::new(false));
    let stop = paused.clone();
    thread::spawn(move || {
        let _ = read();
        stop.store(true, Ordering::Relaxed);
    });
    let context = fetchly::context::Context {
        headers: job.headers,
        relay: None,
    };
    let stem = job
        .stem
        .as_deref()
        .filter(|s| fetchly::valid_name(s))
        .unwrap_or("video");
    let report = |p: fetchly::Progress| {
        if send(json!({"type":"progress","done":p.done,"total":p.total,"message":p.message}))
            .is_err()
        {
            paused.store(true, Ordering::Relaxed)
        }
    };
    if job.direct && job.audio {
        let path = fetchly::direct::download(
            &job.url,
            &root,
            fetchly::direct::Output {
                name: &format!("{stem}.mp3"),
                auto_name: false,
                audio: true,
            },
            context,
            &paused,
            report,
        )?;
        return Ok(fetchly::Outcome {
            path,
            skipped: 0,
            missing: 0,
        });
    }
    fetchly::download_selected(
        &job.url,
        &root,
        stem,
        fetchly::Selection {
            representation: job.representation.as_deref(),
            audio: job.audio,
        },
        context,
        &paused,
        report,
    )
}
fn main() {
    let event = match run() {
        Ok(result) => json!({"type":"complete","path":result.path,"skipped":result.skipped}),
        Err(error) => json!({"type":"error","message":format!("{error:#}")}),
    };
    let _ = send(event);
}
