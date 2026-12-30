//! Internet Archive upload (`ia upload`) and download (`ia download`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use chrono::Local;

use crate::engines::ensure_7z_engine;
use crate::index::{load_index, mark_archive_stored, save_index, UploadedArchive};
use crate::sevenzip::extract_7z_archive;
use crate::util::compute_sha256;

pub fn run_upload_ia(
    ia_bin: &Path,
    input: &Path,
    identifier: &str,
    title: Option<&str>,
    description: &str,
    mediatype: &str,
    retries: u32,
    delete_after: bool,
    index_path: PathBuf,
) -> Result<()> {
    if !input.exists() {
        bail!("upload target {:?} does not exist", input);
    }

    let mut targets: Vec<PathBuf> = Vec::new();
    if input.is_file() {
        targets.push(input.to_path_buf());
    } else if input.is_dir() {
        for entry in fs::read_dir(input)? {
            let path = entry?.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("7z") {
                targets.push(path);
            }
        }
        targets.sort();
    }

    if targets.is_empty() {
        println!("No .7z files found in {:?} to upload.", input);
        return Ok(());
    }

    let mut index = load_index(&index_path)?;
    let item_title = title.unwrap_or(identifier);

    println!(
        "Uploading {} archive(s) to https://archive.org{} ...",
        targets.len(),
        identifier
    );

    for archive_path in targets {
        let archive_name = archive_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("archive.7z")
            .to_string();

        let archive_hash = compute_sha256(&archive_path)?;
        if let Some(prev) = index.uploaded_archives.get(&archive_hash) {
            println!(
                "Skipping {} (already uploaded to {} on {})",
                archive_name, prev.destination, prev.uploaded_at
            );
            continue;
        }

        let size_bytes = fs::metadata(&archive_path)?.len();
        println!(
            "Uploading {} ({:.2} MB) with --checksum --retries={}...",
            archive_name,
            size_bytes as f64 / 1_000_000.0,
            retries
        );

        let status = Command::new(ia_bin)
            .arg("upload")
            .arg(identifier)
            .arg(&archive_path)
            .arg(format!("--metadata=mediatype:{}", mediatype))
            .arg(format!("--metadata=title:{}", item_title))
            .arg(format!("--metadata=description:{}", description))
            .arg("--checksum")
            .arg(format!("--retries={}", retries))
            .status()
            .with_context(|| format!("failed to run {:?}", ia_bin))?;

        if !status.success() {
            bail!(
                "ia upload failed for {} (exit {}). Reminder: Internet Archive does not accept password-protected archives.",
                archive_name,
                status
            );
        }

        mark_archive_stored(
            &mut index,
            &archive_name,
            &archive_hash,
            &format!("ia:{}", identifier),
        );

        index.uploaded_archives.insert(
            archive_hash.clone(),
            UploadedArchive {
                destination: format!("ia:{}", identifier),
                archive_sha256: archive_hash,
                size_bytes,
                uploaded_at: Local::now().to_rfc3339(),
            },
        );
        save_index(&index_path, &index)?;

        if delete_after {
            fs::remove_file(&archive_path)?;
            println!("  Deleted local file {:?}", archive_path);
        }
    }

    println!(
        "All Internet Archive uploads complete: https://archive.org{}",
        identifier
    );
    Ok(())
}

pub fn run_download_ia(
    ia_bin: &Path,
    seven_zip_bin: Option<&Path>,
    identifier: &str,
    output: &Path,
    glob: &str,
    extract: bool,
) -> Result<()> {
    fs::create_dir_all(output)?;
    println!(
        "Downloading '{}' from Internet Archive item '{}' into {:?}...",
        glob, identifier, output
    );

    let status = Command::new(ia_bin)
        .current_dir(output)
        .arg("download")
        .arg(identifier)
        .arg(format!("--glob={}", glob))
        .arg("--checksum")
        .status()
        .with_context(|| format!("failed to run {:?}", ia_bin))?;

    if !status.success() {
        bail!("ia download failed for {} (exit {})", identifier, status);
    }

    let item_dir = output.join(identifier);
    println!("Download complete into {:?}", item_dir);

    if extract && item_dir.exists() {
        let sz_bin = ensure_7z_engine(seven_zip_bin, true)?;
        let extract_dir = output.join("extracted");
        let mut archives: Vec<PathBuf> = fs::read_dir(&item_dir)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("7z"))
            .collect();
        archives.sort();

        for arch in archives {
            println!("Extracting {:?} -> {:?}...", arch, extract_dir);
            extract_7z_archive(&sz_bin, &arch, &extract_dir, None)?;
        }
        println!("All archives extracted to {:?}", extract_dir);
    }

    Ok(())
}
