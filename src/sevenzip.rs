//! 7-Zip archive creation (batch packing) and extraction.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::pack::CandidateFile;
use crate::util::is_already_compressed;

pub fn invoke_7z_batch(
    seven_zip_bin: &Path,
    input_root: &Path,
    archive_path: &Path,
    batch: &[CandidateFile],
    password: Option<&str>,
    level: u8,
) -> Result<()> {
    let temp_dir = std::env::temp_dir();
    let list_path = temp_dir.join(format!(
        "mediapack_list_{}_{}.txt",
        std::process::id(),
        archive_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("batch")
    ));

    {
        let mut list_file = BufWriter::new(File::create(&list_path)?);
        for item in batch {
            writeln!(list_file, "{}", item.rel_name)?;
        }
        list_file.flush()?;
    }

    let effective_level = if batch.iter().all(|f| is_already_compressed(&f.path)) {
        0
    } else {
        level
    };

    let mut cmd = Command::new(seven_zip_bin);
    cmd.current_dir(input_root)
        .arg("a")
        .arg("-t7z")
        .arg(format!("-mx={}", effective_level))
        .arg("-mmt=on")
        .arg("-scsUTF-8")
        .arg("-y");

    if let Some(pwd) = password {
        cmd.arg(format!("-p{}", pwd)).arg("-mhe=on");
    }

    let abs_archive = if archive_path.is_absolute() {
        archive_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(archive_path)
    };

    cmd.arg(&abs_archive)
        .arg(format!("@{}", list_path.to_string_lossy()));

    let output = cmd
        .output()
        .with_context(|| format!("failed to execute {:?}", seven_zip_bin))?;

    let _ = fs::remove_file(&list_path);

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "7-Zip failed on {:?} (exit {}):\n{}",
            abs_archive,
            output.status,
            stderr
        );
    }

    Ok(())
}

pub fn extract_7z_archive(
    seven_zip_bin: &Path,
    archive_path: &Path,
    dest_dir: &Path,
    password: Option<&str>,
) -> Result<()> {
    fs::create_dir_all(dest_dir)?;
    let mut cmd = Command::new(seven_zip_bin);
    cmd.arg("x")
        .arg(archive_path)
        .arg(format!("-o{}", dest_dir.to_string_lossy()))
        .arg("-y");

    if let Some(pwd) = password {
        cmd.arg(format!("-p{}", pwd));
    }

    let status = cmd
        .status()
        .with_context(|| format!("failed to run {:?}", seven_zip_bin))?;

    if !status.success() {
        bail!(
            "7-Zip extraction failed for {:?} (exit {}). Check password if encrypted.",
            archive_path,
            status
        );
    }
    Ok(())
}
