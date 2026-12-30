//! Shared helpers: hashing, size parsing/formatting, EXIF date detection and prompts.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Local, NaiveDateTime};
use exif::{In, Reader as ExifReader, Tag};
use sha2::{Digest, Sha256};

pub fn parse_size_bytes(s: &str) -> Result<u64> {
    let s = s.trim().to_uppercase();
    let num_end = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());

    let num: f64 = s[..num_end]
        .parse()
        .with_context(|| format!("invalid size number in '{}'", s))?;
    let unit = s[num_end..].trim();

    let multiplier: f64 = match unit {
        "" | "B" => 1.0,
        "KB" => 1_000.0,
        "KIB" | "K" => 1024.0,
        "MB" => 1_000_000.0,
        "MIB" | "M" => 1024.0 * 1024.0,
        "GB" => 1_000_000_000.0,
        "GIB" | "G" => 1024.0 * 1024.0 * 1024.0,
        "TB" => 1_000_000_000_000.0,
        "TIB" | "T" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => bail!("unsupported size unit '{}' (use MB, GB, GiB, etc.)", unit),
    };

    let bytes = (num * multiplier) as u64;
    if bytes == 0 {
        bail!("--size must be greater than 0");
    }
    Ok(bytes)
}

/// Human-readable size with two decimals, decimal units (B, KB, MB, GB, TB).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} B", bytes)
    } else {
        format!("{:.2} {}", value, UNITS[unit])
    }
}

pub fn compute_sha256(path: &Path) -> Result<String> {
    let file = File::open(path).with_context(|| format!("failed to open {:?}", path))?;
    let mut reader = BufReader::with_capacity(1024 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn detect_year_month(path: &Path) -> Result<String> {
    if let Some(exif_ym) = try_read_exif_year_month(path) {
        return Ok(exif_ym);
    }
    let meta = fs::metadata(path)?;
    let modified = meta
        .modified()
        .unwrap_or_else(|_| std::time::SystemTime::now());
    let dt: DateTime<Local> = modified.into();
    Ok(dt.format("%Y-%m").to_string())
}

fn try_read_exif_year_month(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "jpg"
            | "jpeg"
            | "tif"
            | "tiff"
            | "heic"
            | "heif"
            | "webp"
            | "png"
            | "dng"
            | "cr2"
            | "nef"
            | "arw"
    ) {
        return None;
    }

    let file = File::open(path).ok()?;
    let mut bufreader = BufReader::new(file);
    let exif = ExifReader::new().read_from_container(&mut bufreader).ok()?;

    for tag in [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime] {
        if let Some(field) = exif.get_field(tag, In::PRIMARY) {
            let val = field.display_value().to_string();
            let cleaned = val.trim().trim_matches('"');
            if cleaned.len() >= 7 {
                let ym = cleaned[..7].replace(':', "-");
                if ym.len() == 7
                    && ym.as_bytes()[4] == b'-'
                    && NaiveDateTime::parse_from_str(
                        &format!("{}-01 00:00:00", ym),
                        "%Y-%m-%d %H:%M:%S",
                    )
                    .is_ok()
                {
                    return Some(ym);
                }
            }
        }
    }
    None
}

pub fn is_already_compressed(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    matches!(
        ext.as_str(),
        "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "gif"
            | "heic"
            | "heif"
            | "mp4"
            | "mkv"
            | "mov"
            | "avi"
            | "webm"
            | "mp3"
            | "aac"
            | "ogg"
            | "flac"
            | "zip"
            | "7z"
            | "gz"
            | "xz"
            | "zst"
            | "rar"
    )
}

pub fn prompt_line(prompt: &str) -> Result<String> {
    print!("{}", prompt);
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(line.trim().to_string())
}
