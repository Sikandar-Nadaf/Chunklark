//! Reuse the initial GET for the prefix. Keep it open for sequential fallback.
use crate::{Lane, Progress, context::Session, queue::MAX_WORKERS};
use anyhow::{Result, ensure};
use reqwest::{Url, blocking::Response};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub struct Transfer<'a> {
    pub client: &'a Session,
    pub url: &'a Url,
    pub dir: &'a Path,
    pub cancel: &'a AtomicBool,
    pub report: &'a (dyn Fn(Progress) + Sync),
}

fn header<'a>(r: &'a Response, key: &str) -> &'a str {
    r.headers()
        .get(key)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
}

impl Transfer<'_> {
    pub fn split(
        &self,
        response: &mut Response,
        file: &mut File,
        done: usize,
        total: usize,
    ) -> Result<usize> {
        let count = (total / (1024 * 1024)).min(MAX_WORKERS);
        let tag = header(response, "etag").to_owned();
        if count < 2
            || !tag.starts_with('"')
            || !tag.ends_with('"')
            || !header(response, "accept-ranges").eq_ignore_ascii_case("bytes")
            || response.headers().contains_key("content-encoding")
            || done > total / count
        {
            return Ok(done);
        }
        let target = response.url().clone();
        let mut lanes = Vec::new();
        let mut parts = Vec::new();
        for i in 0..count {
            let len = total / count + usize::from(i == count - 1) * (total % count);
            let mut have = done;
            if i > 0 {
                let path = self.dir.join(format!("range-{i}"));
                let part = File::options().create(true).append(true).open(&path)?;
                have = part.metadata()?.len() as usize;
                if have > len {
                    part.set_len(0)?;
                    have = 0;
                }
                parts.push((path, part));
            }
            lanes.push(Lane {
                total: len,
                done: have,
                active: usize::from(have < len),
                ..Lane::default()
            });
        }
        let state = Mutex::new((lanes.clone(), Instant::now()));
        let update = |index: usize, n: usize| {
            let mut state = state.lock().unwrap();
            let lane = &mut state.0[index];
            lane.done += n;
            lane.active = usize::from(lane.done < lane.total);
            if n == 0 || state.1.elapsed() >= Duration::from_millis(150) {
                (self.report)(Progress {
                    done: state.0.iter().map(|l| l.done).sum(),
                    total,
                    lanes: state.0.clone(),
                    message: "Downloading".into(),
                });
                state.1 = Instant::now();
            }
        };
        update(0, 0);
        let copy = |i: usize, reader: &mut dyn Read, out: &mut File| -> Result<()> {
            let mut remaining = lanes[i].total - lanes[i].done;
            let mut buf = [0; 65536];
            while remaining > 0 {
                ensure!(!self.cancel.load(Ordering::Relaxed), "Paused");
                let limit = remaining.min(buf.len());
                let n = reader.read(&mut buf[..limit])?;
                ensure!(n > 0, "Incomplete range");
                out.write_all(&buf[..n])?;
                remaining -= n;
                update(i, n);
            }
            Ok(())
        };
        let failures = std::thread::scope(|scope| -> Result<bool> {
            let mut workers = Vec::new();
            for (i, (_, part)) in (1..count).zip(parts.iter_mut()) {
                let start = i * (total / count) + lanes[i].done;
                let end = i * (total / count) + lanes[i].total - 1;
                if start > end {
                    continue;
                }
                let tag = &tag;
                let target = &target;
                let copy = &copy;
                workers.push(scope.spawn(move || -> Result<()> {
                    let mut r = self.client.bounded(self.url, start, end, tag)?;
                    ensure!(
                        r.status() == 206
                            && r.url() == target
                            && header(&r, "etag") == tag
                            && !r.headers().contains_key("content-encoding")
                            && header(&r, "content-range")
                                == format!("bytes {start}-{end}/{total}")
                            && r.content_length()
                                .is_none_or(|n| n as usize == end - start + 1),
                        "Invalid range"
                    );
                    copy(i, &mut r, part)
                }));
            }
            copy(0, response, file)?;
            let mut failed = false;
            for worker in workers {
                failed |= worker.join().unwrap().is_err();
            }
            Ok(failed)
        })?;
        ensure!(!self.cancel.load(Ordering::Relaxed), "Paused");
        // If the server ignored a range or changed versions, continue the original
        // response instead of ever publishing a mixture of versions.
        let prefix = total / count;
        for (path, part) in parts {
            drop(part);
            ensure!(!self.cancel.load(Ordering::Relaxed), "Paused");
            if !failures {
                std::io::copy(&mut File::open(&path)?, file)?;
            }
            fs::remove_file(path)?;
        }
        if failures {
            return Ok(prefix);
        }
        update(0, 0);
        Ok(total)
    }
}

pub fn clear(dir: &Path) -> Result<()> {
    for i in 1..MAX_WORKERS {
        let path = dir.join(format!("range-{i}"));
        if path.try_exists()? {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
