//! `mediapack list` — the archives registry table:
//!
//! ```text
//! ARCHIVE            | DATE (YYYY-MM) | R (REAL)   | C (COMP)   | RATIO | WHERE STORED
//! --------------------+----------------+------------+------------+-------+--------------------
//! 2026-12_part01.7z   | 2026-12        |   1.89 GB  |   1.81 GB  | 95.8% | telegram:saved_messages:msg_4822
//! ```

use std::collections::HashSet;
use std::path::Path;

use anyhow::Result;

use crate::index::{load_index, ArchiveRecord};
use crate::util::format_size;

struct Row {
    archive: String,
    date: String,
    real: String,
    comp: String,
    ratio: String,
    stored: String,
}

fn ratio_str(compressed: u64, real: u64) -> String {
    if real == 0 {
        "-".to_string()
    } else {
        format!("{:.1}%", compressed as f64 / real as f64 * 100.0)
    }
}

pub fn run_list(index_path: &Path, month: Option<&str>, search: Option<&str>) -> Result<()> {
    let index = load_index(index_path)?;

    // BTreeMap values are already sorted by archive name.
    let mut records: Vec<&ArchiveRecord> = index.archives.values().collect();

    if let Some(m) = month {
        let m = m.trim();
        records.retain(|r| r.year_month == m);
    }

    if let Some(query) = search {
        let needle = query.trim().to_lowercase();
        // Archives that contain at least one file matching the search term are
        // matched through the per-file records of the deduplication index.
        let mut archives_with_matching_files: HashSet<String> = HashSet::new();
        for entry in index.entries.values() {
            if entry.original_path.to_lowercase().contains(&needle)
                || entry.archive_name.to_lowercase().contains(&needle)
            {
                archives_with_matching_files.insert(entry.archive_name.clone());
            }
        }
        records.retain(|r| {
            r.name.to_lowercase().contains(&needle)
                || r.year_month.to_lowercase().contains(&needle)
                || r.where_stored.to_lowercase().contains(&needle)
                || archives_with_matching_files.contains(&r.name)
        });
    }

    if records.is_empty() {
        if month.is_some() || search.is_some() {
            println!("No archives in the registry match the given filters.");
        } else {
            println!("No archives tracked yet. Run `mediapack pack` first.");
        }
        return Ok(());
    }

    let rows: Vec<Row> = records
        .iter()
        .map(|r| Row {
            archive: r.name.clone(),
            date: r.year_month.clone(),
            real: format_size(r.real_bytes),
            comp: format_size(r.compressed_bytes),
            ratio: ratio_str(r.compressed_bytes, r.real_bytes),
            stored: r.where_stored.clone(),
        })
        .collect();

    let total_real: u64 = records.iter().map(|r| r.real_bytes).sum();
    let total_comp: u64 = records.iter().map(|r| r.compressed_bytes).sum();

    let header = Row {
        archive: "ARCHIVE".to_string(),
        date: "DATE (YYYY-MM)".to_string(),
        real: "R (REAL)".to_string(),
        comp: "C (COMP)".to_string(),
        ratio: "RATIO".to_string(),
        stored: "WHERE STORED".to_string(),
    };

    let total = Row {
        archive: format!(
            "TOTAL ({} archive{})",
            rows.len(),
            if rows.len() == 1 { "" } else { "s" }
        ),
        date: String::new(),
        real: format_size(total_real),
        comp: format_size(total_comp),
        ratio: ratio_str(total_comp, total_real),
        stored: String::new(),
    };

    let w_archive = rows
        .iter()
        .map(|r| r.archive.len())
        .chain(std::iter::once(header.archive.len()))
        .chain(std::iter::once(total.archive.len()))
        .max()
        .unwrap();
    let w_date = rows
        .iter()
        .map(|r| r.date.len())
        .chain(std::iter::once(header.date.len()))
        .chain(std::iter::once(total.date.len()))
        .max()
        .unwrap();
    let w_real = rows
        .iter()
        .map(|r| r.real.len())
        .chain(std::iter::once(header.real.len()))
        .chain(std::iter::once(total.real.len()))
        .max()
        .unwrap();
    let w_comp = rows
        .iter()
        .map(|r| r.comp.len())
        .chain(std::iter::once(header.comp.len()))
        .chain(std::iter::once(total.comp.len()))
        .max()
        .unwrap();
    let w_ratio = rows
        .iter()
        .map(|r| r.ratio.len())
        .chain(std::iter::once(header.ratio.len()))
        .chain(std::iter::once(total.ratio.len()))
        .max()
        .unwrap();
    let w_stored = rows
        .iter()
        .map(|r| r.stored.len())
        .chain(std::iter::once(header.stored.len()))
        .chain(std::iter::once(total.stored.len()))
        .max()
        .unwrap();

    let separator = "-".repeat(
        w_archive + 3 + w_date + 3 + w_real + 3 + w_comp + 3 + w_ratio + 3 + w_stored,
    );

    let print_row = |r: &Row| {
        println!(
            "{:<a$} | {:<d$} | {:>r$} | {:>c$} | {:>p$} | {}",
            r.archive,
            r.date,
            r.real,
            r.comp,
            r.ratio,
            r.stored,
            a = w_archive,
            d = w_date,
            r = w_real,
            c = w_comp,
            p = w_ratio
        );
    };

    print_row(&header);
    println!("{}", separator);
    for row in &rows {
        print_row(row);
    }
    println!("{}", separator);
    print_row(&total);

    Ok(())
}
