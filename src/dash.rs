use crate::playlist::{Format, Plan};
use anyhow::{Context, Result, ensure};
use reqwest::Url;
use roxmltree::{Document, Node};

fn child<'a, 'b>(n: Node<'a, 'b>, tag: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|c| c.tag_name().name() == tag)
}
fn expand(pattern: &str, rep: Node, number: u64, time: u64) -> Result<String> {
    let mut result = String::new();
    for (i, part) in pattern.split('$').enumerate() {
        if i % 2 == 0 {
            result.push_str(part);
            continue;
        }
        let (key, width) = if let Some((key, spec)) = part.split_once("%0") {
            (key, spec.trim_end_matches('d').parse::<usize>()?)
        } else {
            (part, 0)
        };
        ensure!(width <= 32, "Invalid DASH width");
        let value = match key {
            "Number" => number.to_string(),
            "Time" => time.to_string(),
            "RepresentationID" => rep.attribute("id").context("Missing ID")?.into(),
            "Bandwidth" => rep
                .attribute("bandwidth")
                .context("Missing bandwidth")?
                .into(),
            _ => anyhow::bail!("Unsupported DASH template"),
        };
        result.push_str(&format!("{value:0>width$}"));
    }
    Ok(result)
}
pub fn parse(text: &str, mut base: Url, selection: crate::Selection) -> Result<Plan> {
    let doc = Document::parse(text)?;
    let root = doc.root_element();
    ensure!(
        root.tag_name().name() == "MPD"
            && root.attribute("type") != Some("dynamic")
            && root
                .children()
                .filter(|n| n.tag_name().name() == "Period")
                .count()
                == 1,
        "Expected static single-period DASH"
    );
    ensure!(
        !doc.descendants()
            .any(|n| n.tag_name().name() == "ContentProtection"),
        "Protected stream"
    );
    let rep = doc
        .descendants()
        .filter(|n| {
            n.tag_name().name() == "Representation"
                && n.attribute("mimeType")
                    .or_else(|| n.parent()?.attribute("mimeType"))
                    == Some(if selection.audio {
                        "audio/mp4"
                    } else {
                        "video/mp4"
                    })
        })
        .filter(|n| {
            selection
                .representation
                .is_none_or(|id| n.attribute("id") == Some(id))
        })
        .max_by_key(|n| {
            n.attribute("bandwidth")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        })
        .context("Selected MP4 representation unavailable")?;
    let group = rep.parent().context("Missing adaptation set")?;
    for n in [root, group.parent().context("Missing period")?, group, rep] {
        if let Some(path) = child(n, "BaseURL").and_then(|n| n.text()) {
            base = base.join(path.trim())?
        }
    }
    let template = child(rep, "SegmentTemplate")
        .or_else(|| child(group, "SegmentTemplate"))
        .context("Missing DASH template")?;
    let timeline = child(template, "SegmentTimeline").context("Missing explicit timeline")?;
    let mut number = template.attribute("startNumber").unwrap_or("1").parse()?;
    let mut time = 0;
    let url = |name: &str, n, t| -> Result<Url> {
        Ok(base.join(&expand(
            template.attribute(name).context("Missing DASH URL")?,
            rep,
            n,
            t,
        )?)?)
    };
    let mut parts = vec![url("initialization", number, time)?];
    for item in timeline.children().filter(|n| n.tag_name().name() == "S") {
        if let Some(t) = item.attribute("t") {
            time = t.parse()?
        }
        let repeat = item.attribute("r").unwrap_or("0").parse::<usize>()?;
        let duration = item
            .attribute("d")
            .context("Missing duration")?
            .parse::<u64>()?;
        ensure!(
            duration > 0 && repeat < 100000 - parts.len(),
            "Unsupported timeline"
        );
        for _ in 0..=repeat {
            parts.push(url("media", number, time)?);
            number = number.checked_add(1).context("Invalid sequence")?;
            time = time.checked_add(duration).context("Invalid timestamp")?;
        }
    }
    ensure!(parts.len() > 1, "Empty timeline");
    Ok(Plan {
        parts,
        format: Format::Mp4,
    })
}
