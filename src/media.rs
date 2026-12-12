use crate::playlist::Format;
use anyhow::{Result, bail, ensure};
use std::{
    path::Path,
    process::{Command, Stdio},
};

pub fn placeholder(data: &[u8]) -> bool {
    data.len() <= 1024 && data.starts_with(b"\x89PNG\r\n\x1a\n")
}

pub fn validate(data: &[u8], format: Format, index: usize) -> Result<&[u8]> {
    if format == Format::Ts {
        // Ignore metadata before the first complete run of transport packets.
        let mut offset = data.len();
        for packet in data.rchunks_exact(188) {
            if packet[0] != 0x47 {
                break;
            }
            offset -= 188;
        }
        ensure!(
            data.len() - offset >= 376 && offset <= 1048576,
            "Invalid transport segment"
        );
        return Ok(&data[offset..]);
    }
    let mut rest = data;
    let target = if index == 0 { b"moov" } else { b"moof" };
    while rest.len() >= 8 {
        let mut size = u32::from_be_bytes(rest[..4].try_into()?) as usize;
        if size == 1 && rest.len() >= 16 {
            size = u64::from_be_bytes(rest[8..16].try_into()?).try_into()?;
            ensure!(size >= 16, "Invalid extended box")
        }
        ensure!((8..=rest.len()).contains(&size), "Invalid MP4 box");
        if &rest[4..8] == target {
            return Ok(data);
        }
        rest = &rest[size..];
    }
    bail!("Missing MP4 box")
}

pub fn convert(
    input: &Path,
    output: &Path,
    format: Option<Format>,
    gaps: bool,
    audio: bool,
) -> Result<()> {
    let bundled = std::env::current_exe()?.with_file_name("ffmpeg.exe");
    let mut command = Command::new(if bundled.is_file() {
        bundled
    } else {
        "ffmpeg".into()
    });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    // Skipping TS segments creates expected continuity counter jumps.
    if !gaps {
        command.arg("-xerror");
    } else if format == Some(Format::Ts) {
        command.args(["-dts_delta_threshold", "0.5"]);
    }
    command.args([
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-protocol_whitelist",
        "file",
    ]);
    match format {
        Some(Format::Ts) => {
            command.args(["-f", "mpegts"]);
        }
        Some(Format::Mp4) => {
            command.args(["-f", "mov"]);
        }
        None => {
            command.args(["-format_whitelist", "mov,matroska,webm,mpegts,avi,ogg"]);
        }
    }
    command.arg("-i").arg(input);
    if audio {
        command.args([
            "-map",
            "0:a:0",
            "-vn",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "192k",
            "-f",
            "mp3",
        ]);
    } else {
        command.args([
            "-map",
            "0:v:0",
            "-map",
            "0:a?",
            "-c",
            "copy",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ]);
    }
    let status = command
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if audio {
        ensure!(
            status.success(),
            "No usable audio track or MP3 conversion failed"
        )
    }
    ensure!(
        status.success(),
        "FFmpeg could not remux the video. Validated parts retained"
    );
    Ok(())
}
