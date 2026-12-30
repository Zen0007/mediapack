//! Scan, deduplicate, group by YYYY-MM and pack into size-limited .7z archives.
//! Every created archive is recorded in the archives registry of the index.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use chrono::Local;
use indicatif::{ProgressBar, ProgressStyle};
use walkdir::WalkDir;

use crate::index::{load_index, save_index, ArchiveRecord, IndexedFile};
use crate::sevenzip::invoke_7z_batch;
use crate::util::{compute_sha256, detect_year_month, parse_size_bytes};

#[derive(Debug, Clone)]
pub struct CandidateFile {
    pub path: PathBuf,
    pub rel_name: String,
    pub size: u64,
    pub sha256: String,
    pub year_month: String,
}

pub fn run_pack(
    seven_zip_bin: &Path,
    input: &Path,
    output: &Path,
    size_str: &str,
    password: Option<&str>,
    level: u8,
    index_path: PathBuf,
    dry_run: bool,
) -> Result<()> {
    if !input.exists() || !input.is_dir() {
        bail!(
            "input path {:?} does not exist or is not a directory",
            input
        );
    }

    let max_bytes = parse_size_bytes(size_str)?;
    let mut index = load_index(&index_path)?;

    println!("Using 7-Zip engine: {:?}", seven_zip_bin);
    println!(
        "Scanning {:?} (strict max archive size: {} bytes, indexed files: {})...",
        input,
        max_bytes,
        index.entries.len()
    );

    let all_paths: Vec<PathBuf> = WalkDir::new(input)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .collect();

    let scan_pb = ProgressBar::new(all_paths.len() as u64);
    scan_pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} files hashed ({eta})")
            .unwrap()
            .progress_chars("##-"),
    );

    let mut grouped: BTreeMap<String, Vec<CandidateFile>> = BTreeMap::new();
    let mut skipped_duplicates = 0usize;
    let mut skipped_too_large = 0usize;
    let mut seen_in_batch: HashMap<String, PathBuf> = HashMap::new();
    let header_margin = 16 * 1024u64;

    for path in all_paths {
        let file_size = fs::metadata(&path)?.len();

        if file_size + header_margin > max_bytes {
            eprintln!(
                "Skipping {:?} ({} bytes): single file exceeds --size limit ({} bytes)",
                path, file_size, max_bytes
            );
            skipped_too_large += 1;
            scan_pb.inc(1);
            continue;
        }

        let hash = compute_sha256(&path)?;
        if index.entries.contains_key(&hash) || seen_in_batch.contains_key(&hash) {
            skipped_duplicates += 1;
            scan_pb.inc(1);
            continue;
        }

        seen_in_batch.insert(hash.clone(), path.clone());
        let ym = detect_year_month(&path)?;
        let rel_name = path
            .strip_prefix(input)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");

        grouped.entry(ym.clone()).or_default().push(CandidateFile {
            path,
            rel_name,
            size: file_size,
            sha256: hash,
            year_month: ym,
        });

        scan_pb.inc(1);
    }
    scan_pb.finish_and_clear();

    let total_new_files: usize = grouped.values().map(|v| v.len()).sum();
    println!(
        "Found {} new unique files across {} Year-Month groups (skipped {} duplicates, {} oversized).",
        total_new_files,
        grouped.len(),
        skipped_duplicates,
        skipped_too_large
    );

    if total_new_files == 0 {
        println!("Nothing new to archive.");
        return Ok(());
    }

    fs::create_dir_all(output)?;
    let now_str = Local::now().to_rfc3339();

    for (ym, mut files) in grouped {
        files.sort_by(|a, b| a.rel_name.cmp(&b.rel_name));

        let mut batches: Vec<Vec<CandidateFile>> = Vec::new();
        let mut current_batch: Vec<CandidateFile> = Vec::new();
        let mut current_bytes = header_margin;

        for file in files {
            let entry_overhead = 128 + file.rel_name.len() as u64;
            if !current_batch.is_empty() && current_bytes + file.size + entry_overhead > max_bytes {
                batches.push(current_batch);
                current_batch = Vec::new();
                current_bytes = header_margin;
            }
            current_bytes += file.size + entry_overhead;
            current_batch.push(file);
        }
        if !current_batch.is_empty() {
            batches.push(current_batch);
        }

        let mut part_num = 1usize;
        loop {
            let candidate = output.join(format!("{}_part{:02}.7z", ym, part_num));
            if !candidate.exists() {
                break;
            }
            part_num += 1;
        }

        for batch in batches {
            let archive_name = format!("{}_part{:02}.7z", ym, part_num);
            let archive_path = output.join(&archive_name);
            let batch_raw_bytes: u64 = batch.iter().map(|f| f.size).sum();

            if dry_run {
                println!(
                    "  [DRY RUN] {} -> {} files ({:.2} MB raw)",
                    archive_name,
                    batch.len(),
                    batch_raw_bytes as f64 / 1_000_000.0
                );
                part_num += 1;
                continue;
            }

            println!(
                "Packing {} ({} files, {:.2} MB raw)...",
                archive_name,
                batch.len(),
                batch_raw_bytes as f64 / 1_000_000.0
            );

            invoke_7z_batch(seven_zip_bin, input, &archive_path, &batch, password, level)?;

            let final_size = fs::metadata(&archive_path)?.len();
            println!(
                "  Created {} ({:.2} MB on disk)",
                archive_name,
                final_size as f64 / 1_000_000.0
            );

            let archive_abs_path = if archive_path.is_absolute() {
                archive_path.to_path_buf()
            } else {
                std::env::current_dir()?.join(&archive_path)
            };
            let archive_hash = compute_sha256(&archive_path)?;

            // Archives registry: real (R) vs compressed (C) sizes and storage location.
            index.archives.insert(
                archive_name.clone(),
                ArchiveRecord {
                    name: archive_name.clone(),
                    year_month: ym.clone(),
                    real_bytes: batch_raw_bytes,
                    compressed_bytes: final_size,
                    created_at: now_str.clone(),
                    sha256: archive_hash,
                    where_stored: format!("local:{}", archive_abs_path.to_string_lossy()),
                },
            );

            for file in &batch {
                index.entries.insert(
                    file.sha256.clone(),
                    IndexedFile {
                        original_path: file.path.to_string_lossy().to_string(),
                        year_month: file.year_month.clone(),
                        archive_name: archive_name.clone(),
                        size_bytes: file.size,
                        archived_at: now_str.clone(),
                    },
                );
            }
            save_index(&index_path, &index)?;
            part_num += 1;
        }
    }

    if !dry_run {
        println!("Done! Deduplication index updated at {:?}", index_path);
    }
    Ok(())
}
