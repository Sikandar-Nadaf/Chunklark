use crate::{Progress, storage};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub struct Output<'a> {
    pub name: &'a str,
    pub auto_name: bool,
    pub audio: bool,
}
pub fn download(
    source: &str,
    root: &Path,
    output: Output,
    context: crate::context::Context,
    cancel: &AtomicBool,
    report: impl Fn(Progress) + Sync,
) -> Result<PathBuf> {
    let Output {
        name,
        auto_name,
        audio,
    } = output;
    let dir = root
        .join(".parts")
        .join(format!("direct-{:x}", Sha256::digest(source)));
    fs::create_dir_all(&dir)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    lock.try_lock()?;
    let partial = dir.join("data");
    let validator = dir.join("etag");
    let url = reqwest::Url::parse(source)?;
    let client = crate::context::Session::new(url.clone(), context, Duration::from_secs(7200))?;
    let mut done = partial.metadata().map(|m| m.len() as usize).unwrap_or(0);
    let tag = fs::read_to_string(&validator).unwrap_or_default();
    let resume = done > 0 && tag.starts_with('"');
    let response = client.get(&url, resume.then_some((done, tag.as_str())))?;
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let suggested = response
        .headers()
        .get("content-disposition")
        .and_then(|v| v.to_str().ok())
        .and_then(disposition_name);
    let html = mime == "text/html"
        && !name.to_ascii_lowercase().ends_with(".html")
        && !name.to_ascii_lowercase().ends_with(".htm")
        && suggested.is_none();
    let needs_session = matches!(response.status().as_u16(), 401 | 403 | 404) || html;
    let fallback = if needs_session {
        client.browser(response.url(), 64 * 1024 * 1024)
    } else {
        None
    };
    ensure!(
        !html || fallback.is_some() || response.status() != 200,
        "The server returned a web page. Choose a direct file link."
    );
    let output = if auto_name && fallback.is_none() {
        // A response header must not silently change a visible file extension.
        suggested
            .filter(|candidate| {
                Path::new(name).extension().is_none_or(|ext| {
                    Path::new(candidate)
                        .extension()
                        .is_some_and(|other| ext.eq_ignore_ascii_case(other))
                })
            })
            .unwrap_or_else(|| infer_extension(name, &mime))
    } else {
        name.to_owned()
    };
    let total = if fallback.is_some() || response.status() == 200 {
        done = 0;
        fallback
            .as_ref()
            .map(Vec::len)
            .or_else(|| response.content_length().map(|n| n as usize))
            .unwrap_or(0)
    } else {
        ensure!(
            response.status() == 206 && resume,
            "HTTP {}",
            response.status()
        );
        let range = response
            .headers()
            .get("content-range")
            .and_then(|h| h.to_str().ok())
            .unwrap_or("");
        let total = range
            .rsplit_once('/')
            .and_then(|(_, n)| n.parse::<usize>().ok())
            .unwrap_or(0);
        ensure!(
            total > done
                && range == format!("bytes {done}-{}/{total}", total - 1)
                && response
                    .content_length()
                    .is_none_or(|n| n as usize == total - done)
                && response
                    .headers()
                    .get("etag")
                    .is_none_or(|h| h.as_bytes() == tag.as_bytes()),
            "Invalid resume response"
        );
        total
    };
    let mut file = File::options()
        .write(true)
        .create(true)
        .append(done > 0)
        .truncate(done == 0)
        .open(&partial)?;
    if done == 0 {
        crate::ranges::clear(&dir)?;
        fs::write(
            &validator,
            response
                .headers()
                .get("etag")
                .map(|h| h.as_bytes())
                .unwrap_or_default(),
        )?;
    }
    let mut response: Box<dyn Read> = match fallback {
        Some(bytes) => {
            fs::write(&validator, [])?;
            Box::new(std::io::Cursor::new(bytes))
        }
        None => {
            let mut response = response;
            done = crate::ranges::Transfer {
                client: &client,
                url: &url,
                dir: &dir,
                cancel,
                report: &report,
            }
            .split(&mut response, &mut file, done, total)?;
            Box::new(response)
        }
    };
    let mut buf = [0; 65536];
    let mut tick = Instant::now();
    while total == 0 || done < total {
        ensure!(!cancel.load(Ordering::Relaxed), "Paused");
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        done += n;
        if tick.elapsed().as_millis() >= 150 {
            report(Progress {
                lanes: Vec::new(),
                done,
                total,
                message: "Downloading".into(),
            });
            tick = Instant::now();
        }
    }
    drop(file);
    ensure!(total == 0 || total == done, "Incomplete response");
    crate::ranges::clear(&dir)?;
    if audio {
        report(Progress {
            done,
            total: done,
            lanes: vec![],
            message: "Preparing MP3 with FFmpeg".into(),
        });
        let converted = dir.join("audio.mp3");
        crate::media::convert(&partial, &converted, None, false, true)?;
        let path = storage::publish_file(&converted, root, name)?;
        let _ = fs::remove_file(partial);
        return Ok(path);
    }
    // Video links still get container checks. Generic files are saved byte-for-byte.
    let ext = Path::new(&output)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "mp4" | "webm") {
        let mut header = [0; 8];
        File::open(&partial)?.read_exact(&mut header)?;
        ensure!(
            header.starts_with(&[26, 69, 223, 163])
                || matches!(&header[4..], b"ftyp" | b"moov" | b"free" | b"mdat"),
            "Expected MP4 or WebM media"
        );
    }
    // Mark internet downloads before the final filename becomes visible.
    #[cfg(windows)]
    {
        let mut zone = partial.as_os_str().to_os_string();
        zone.push(":Zone.Identifier");
        fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
    }
    storage::publish_file(&partial, root, &output)
}

fn disposition_name(header: &str) -> Option<String> {
    let mut plain = None;
    for attribute in header.split(';').skip(1) {
        let Some((key, value)) = attribute.trim().split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key.eq_ignore_ascii_case("filename*") {
            let mut parts = value.splitn(3, '\'');
            if parts.next()?.eq_ignore_ascii_case("utf-8")
                && let Some(encoded) = parts.nth(1)
                && let Ok(name) = percent_encoding::percent_decode_str(encoded).decode_utf8()
                && storage::valid_name(&name)
            {
                return Some(name.into_owned());
            }
        } else if key.eq_ignore_ascii_case("filename") && storage::valid_name(value) {
            plain = Some(value.to_owned());
        }
    }
    plain
}

fn infer_extension(name: &str, mime: &str) -> String {
    if Path::new(name).extension().is_some() {
        return name.into();
    }
    let ext = match mime {
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "text/plain" => "txt",
        "application/json" => "json",
        "text/csv" => "csv",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/wav" => "wav",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => return name.into(),
    };
    format!("{name}.{ext}")
}

#[test]
fn suggested_names_are_safe() {
    assert_eq!(
        disposition_name("attachment; filename=old.pdf; filename*=UTF-8''A%20B.pdf").as_deref(),
        Some("A B.pdf")
    );
    for name in [
        "../file",
        "..\\file",
        "NUL.txt",
        "report:stream",
        "a.",
        ".",
        "LPT1",
    ] {
        assert!(disposition_name(&format!("attachment; filename={name}")).is_none());
    }
    assert_eq!(
        infer_extension("archive.tar.gz", "application/zip"),
        "archive.tar.gz"
    );
}
