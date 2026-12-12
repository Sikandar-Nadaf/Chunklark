use crate::context::Session;
use crate::{dash, http};
use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Ts,
    Mp4,
}
pub struct Plan {
    pub parts: Vec<Url>,
    pub format: Format,
}

pub fn load(client: &Session, source: &Url, selection: crate::Selection) -> Result<Plan> {
    let mut url = source.clone();
    for _ in 0..4 {
        let (base, data) = http::get(client, &url, 4 * 1024 * 1024)?;
        let text = std::str::from_utf8(&data)?
            .trim_start_matches('\u{feff}')
            .trim();
        if text.starts_with('<') {
            return dash::parse(text, base, selection);
        }
        ensure!(text.starts_with("#EXTM3U"), "Expected HLS or DASH playlist");
        let lines: Vec<_> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        ensure!(
            !lines
                .iter()
                .any(|l| l.starts_with("#EXT-X-KEY:") || l.starts_with("#EXT-X-SESSION-KEY:")),
            "Encrypted streams unsupported"
        );
        let best = lines
            .windows(2)
            .filter_map(|pair| {
                let attributes = pair[0].strip_prefix("#EXT-X-STREAM-INF:")?;
                let rate = attributes
                    .split(',')
                    .find_map(|s| s.trim().strip_prefix("BANDWIDTH=")?.parse::<u64>().ok())
                    .unwrap_or(0);
                Some((rate, pair[1]))
            })
            .max_by_key(|v| v.0);
        if let Some((_, path)) = best {
            ensure!(!path.starts_with('#'), "Invalid variant");
            url = base.join(path)?;
            continue;
        }
        return hls(&lines, base);
    }
    bail!("Too many nested playlists")
}
fn hls(lines: &[&str], base: Url) -> Result<Plan> {
    ensure!(
        lines.contains(&"#EXT-X-ENDLIST"),
        "Live or unfinished playlist"
    );
    let mut parts = Vec::new();
    let mut format = Format::Ts;
    for &line in lines {
        ensure!(
            ![
                "#EXT-X-BYTERANGE",
                "#EXT-X-DISCONTINUITY:",
                "#EXT-X-GAP",
                "#EXT-X-SKIP",
                "#EXT-X-PART:"
            ]
            .iter()
            .any(|s| line.starts_with(s))
                && line != "#EXT-X-DISCONTINUITY",
            "Unsupported partial or discontinuous playlist"
        );
        if line.starts_with("#EXT-X-MAP:") {
            ensure!(
                parts.is_empty() && !line.contains("BYTERANGE"),
                "Unsupported initialization map"
            );
            let path = line
                .split_once("URI=\"")
                .and_then(|(_, s)| s.split_once('"'))
                .context("Missing initialization URL")?
                .0;
            parts.push(base.join(path)?);
            format = Format::Mp4;
        } else if !line.starts_with('#') {
            parts.push(base.join(line)?)
        }
        ensure!(parts.len() <= 100000, "Too many segments");
    }
    ensure!(
        parts.len() > usize::from(format == Format::Mp4),
        "Empty playlist"
    );
    Ok(Plan { parts, format })
}
