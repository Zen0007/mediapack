//! Well-known paths used across mediapack (app data dir, index, session, managed binaries).

use std::path::PathBuf;

use anyhow::{Context, Result};

pub fn app_data_dir() -> Result<PathBuf> {
    let base = dirs::data_local_dir()
        .context("could not determine local data directory for current OS")?;
    Ok(base.join("mediapack"))
}

pub fn default_index_path() -> Result<PathBuf> {
    Ok(app_data_dir()?.join("index.json"))
}

pub fn telegram_session_path() -> Result<PathBuf> {
    Ok(app_data_dir()?.join("telegram.session"))
}

pub fn telegram_creds_path() -> Result<PathBuf> {
    Ok(app_data_dir()?.join("telegram_creds.json"))
}

pub fn managed_7z_path() -> Result<PathBuf> {
    let bin_name = if cfg!(windows) { "7zr.exe" } else { "7zz" };
    Ok(app_data_dir()?.join("bin").join(bin_name))
}

pub fn managed_ia_path() -> Result<PathBuf> {
    let bin_name = if cfg!(windows) { "ia.exe" } else { "ia" };
    Ok(app_data_dir()?.join("bin").join(bin_name))
}
