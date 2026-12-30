//! `mediapack stats` — statistics from the persistent index.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::Result;

use crate::index::load_index;
use crate::util::format_size;

pub fn run_stats(index_path: PathBuf) -> Result<()> {
    let index = load_index(&index_path)?;
    let total_bytes: u64 = index.entries.values().map(|e| e.size_bytes).sum();
    let mut by_ym: BTreeMap<String, (usize, u64)> = BTreeMap::new();

    for entry in index.entries.values() {
        let stat = by_ym.entry(entry.year_month.clone()).or_insert((0, 0));
        stat.0 += 1;
        stat.1 += entry.size_bytes;
    }

    let archives_real: u64 = index.archives.values().map(|a| a.real_bytes).sum();
    let archives_comp: u64 = index.archives.values().map(|a| a.compressed_bytes).sum();

    println!("Index path: {:?}", index_path);
    println!(
        "Total unique archived files: {} ({:.2} GB)",
        index.entries.len(),
        total_bytes as f64 / 1_000_000_000.0
    );
    println!(
        "Total uploaded archives tracked: {}",
        index.uploaded_archives.len()
    );
    println!(
        "Packed archives in registry: {} ({} raw -> {} compressed)",
        index.archives.len(),
        format_size(archives_real),
        format_size(archives_comp)
    );
    for (ym, (count, bytes)) in by_ym {
        println!(
            "  {}: {} files ({:.2} MB)",
            ym,
            count,
            bytes as f64 / 1_000_000.0
        );
    }
    Ok(())
}
