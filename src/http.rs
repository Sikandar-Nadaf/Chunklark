use crate::context::Session;
use anyhow::{Result, ensure};
use reqwest::Url;
use std::io::Read;

pub fn get(client: &Session, url: &Url, limit: u64) -> Result<(Url, Vec<u8>)> {
    get_tracked(client, url, limit, |_| {})
}
pub fn get_tracked(
    client: &Session,
    url: &Url,
    limit: u64,
    mut on_bytes: impl FnMut(f64),
) -> Result<(Url, Vec<u8>)> {
    let response = client.get(url, None)?;
    let base = response.url().clone();
    if matches!(response.status().as_u16(), 401 | 403 | 404)
        && let Some(bytes) = client.browser(&base, limit as usize)
    {
        return Ok((base, bytes));
    }
    // Preserve the status for the retry policy without exposing signed URLs.
    response
        .error_for_status_ref()
        .map_err(|e| e.without_url())?;
    ensure!(response.status() == 200, "HTTP {}", response.status());

    let mut bytes = Vec::new();
    let size = response.content_length().filter(|n| *n > 0);
    let mut stream = response.take(limit + 1);
    let mut buf = [0; 32768];
    let mut last = std::time::Instant::now();
    let mut reported = 0;
    loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        if let Some(len) = size
            && (last.elapsed().as_millis() >= 120 || (bytes.len() - reported) as u64 * 20 >= len)
            && (bytes.len() as u64) < len
        {
            reported = bytes.len();
            on_bytes(bytes.len() as f64 / len as f64);
            last = std::time::Instant::now();
        }
    }
    ensure!(bytes.len() as u64 <= limit, "Response exceeded size limit");
    if (bytes.starts_with(b"<html") || bytes.starts_with(b"<!DOCTYPE html"))
        && let Some(media) = client.browser(&base, limit as usize)
    {
        return Ok((base, media));
    }
    Ok((base, bytes))
}
