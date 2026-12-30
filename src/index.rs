//! The persistent `index.json`: SHA-256 deduplication entries, upload history and
//! the archives registry (real/compressed sizes, date, storage destination).

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct DedupIndex {
    pub entries: HashMap<String, IndexedFile>,
    #[serde(default)]
    pub uploaded_archives: HashMap<String, UploadedArchive>,
    /// Registry of every packed archive, keyed by archive name (sorted for display).
    /// Backs the `mediapack list` command.
    #[serde(default)]
    pub archives: BTreeMap<String, ArchiveRecord>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct IndexedFile {
    pub original_path: String,
    pub year_month: String,
    pub archive_name: String,
    pub size_bytes: u64,
    pub archived_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UploadedArchive {
    pub destination: String,
    pub archive_sha256: String,
    pub size_bytes: u64,
    pub uploaded_at: String,
}

/// One packed .7z archive in the registry behind `mediapack list`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ArchiveRecord {
    pub name: String,
    pub year_month: String,
    /// Sum of the original uncompressed file sizes packed into the archive (R).
    pub real_bytes: u64,
    /// Actual .7z archive size on disk after 7-Zip compression (C).
    pub compressed_bytes: u64,
    /// RFC 3339 creation date.
    pub created_at: String,
    /// SHA-256 of the .7z file itself (used to match the record on upload).
    pub sha256: String,
    /// Storage location: `local:<path>`, `telegram:saved_messages:msg_<ID>` or `ia:<identifier>`.
    pub where_stored: String,
}

/// Update `where_stored` on the registry record for this archive (matched by name,
/// falling back to the archive's SHA-256 for renamed/moved files). Called after a
/// successful upload, so the registry stays correct even when `--delete-after`
/// removes the local .7z file.
pub fn mark_archive_stored(index: &mut DedupIndex, name: &str, sha256: &str, destination: &str) {
    if let Some(record) = index.archives.get_mut(name) {
        record.where_stored = destination.to_string();
        return;
    }
    for record in index.archives.values_mut() {
        if record.sha256 == sha256 {
            record.where_stored = destination.to_string();
            return;
        }
    }
}

pub fn load_index(path: &Path) -> Result<DedupIndex> {
    if !path.exists() {
        return Ok(DedupIndex::default());
    }
    let file = File::open(path).with_context(|| format!("failed to open index {:?}", path))?;
    let idx: DedupIndex = serde_json::from_reader(BufReader::new(file))
        .with_context(|| format!("invalid JSON in {:?}", path))?;
    Ok(idx)
}

pub fn save_index(path: &Path, index: &DedupIndex) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let file = File::create(&tmp_path)?;
    serde_json::to_writer_pretty(BufWriter::new(file), index)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}
