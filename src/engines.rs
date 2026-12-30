//! Discovery, download and setup of the external engines: standalone 7-Zip (7zz)
//! and the Internet Archive CLI (ia).

use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};

use crate::paths::{managed_7z_path, managed_ia_path};

pub fn find_7z_binary(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    if let Ok(managed) = managed_7z_path() {
        if managed.exists() {
            return Some(managed);
        }
    }
    let candidates: &[&str] = if cfg!(windows) {
        &[
            "7zz.exe",
            "7z.exe",
            "7zr.exe",
            r"C:\Program Files\7-Zip\7z.exe",
            r"C:\Program Files (x86)\7-Zip\7z.exe",
        ]
    } else {
        &["7zz", "7z", "7za"]
    };

    for candidate in candidates {
        let p = Path::new(candidate);
        if p.is_absolute() && p.exists() {
            return Some(p.to_path_buf());
        }
        if Command::new(candidate)
            .arg("--help")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
        {
            return Some(PathBuf::from(candidate));
        }
    }
    None
}

pub fn find_ia_binary(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    if let Ok(managed) = managed_ia_path() {
        if managed.exists() {
            return Some(managed);
        }
    }
    let candidate = if cfg!(windows) { "ia.exe" } else { "ia" };
    if Command::new(candidate)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
    {
        return Some(PathBuf::from(candidate));
    }
    // pip --user installs the entry point here, which may not be on PATH.
    if !cfg!(windows) {
        if let Some(home) = dirs::home_dir() {
            let user_bin = home.join(".local").join("bin").join("ia");
            if user_bin.exists() {
                return Some(user_bin);
            }
        }
    }
    None
}

pub fn download_standalone_7z() -> Result<PathBuf> {
    let dest_bin = managed_7z_path()?;
    let bin_dir = dest_bin.parent().unwrap();
    fs::create_dir_all(bin_dir)?;

    println!("Querying latest official ip7z/7zip release...");
    let release_json: serde_json::Value = ureq::get("https://api.github.com/repos/ip7z/7zip/releases/latest")
        .set("User-Agent", "mediapack-rust-cli")
        .call()
        .context("failed to reach GitHub API for ip7z/7zip")?
        .into_json()
        .context("failed to parse GitHub release JSON")?;

    let suffix = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "-linux-x64.tar.xz",
        ("linux", "aarch64") => "-linux-arm64.tar.xz",
        ("linux", "x86") => "-linux-x86.tar.xz",
        ("macos", _) => "-mac.tar.xz",
        ("windows", _) => "7zr.exe",
        (os, arch) => bail!(
            "unsupported OS/architecture for auto-download: {}/{}",
            os,
            arch
        ),
    };

    let assets = release_json["assets"]
        .as_array()
        .context("no release assets found in GitHub response")?;

    let asset = assets
        .iter()
        .find(|a| {
            a["name"]
                .as_str()
                .map(|n| n.ends_with(suffix))
                .unwrap_or(false)
        })
        .with_context(|| format!("could not find release asset matching '{}'", suffix))?;

    let asset_name = asset["name"].as_str().unwrap();
    let download_url = asset["browser_download_url"]
        .as_str()
        .context("missing browser_download_url")?;

    println!("Downloading {} ...", asset_name);
    let resp = ureq::get(download_url)
        .set("User-Agent", "mediapack-rust-cli")
        .call()
        .with_context(|| format!("failed to download {}", download_url))?;

    let archive_path = bin_dir.join(asset_name);
    {
        let mut reader = resp.into_reader();
        let mut out = BufWriter::new(File::create(&archive_path)?);
        io::copy(&mut reader, &mut out)?;
    }

    if cfg!(windows) {
        fs::rename(&archive_path, &dest_bin)?;
    } else {
        let status = Command::new("tar")
            .args([
                "-xJf",
                archive_path.to_str().unwrap(),
                "-C",
                bin_dir.to_str().unwrap(),
                "7zz",
            ])
            .status()
            .context("failed to run `tar` to extract 7zz")?;

        let _ = fs::remove_file(&archive_path);
        if !status.success() {
            bail!("`tar` exited with status {} while extracting 7zz", status);
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&dest_bin)?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&dest_bin, perms)?;
        }
    }

    println!("Installed standalone 7-Zip engine at {:?}", dest_bin);
    Ok(dest_bin)
}

/// The Internet Archive CLI is a Python package (no standalone binary exists),
/// so install it with pip when possible.
pub fn install_ia_cli() -> Result<PathBuf> {
    if let Some(bin) = find_ia_binary(None) {
        return Ok(bin);
    }
    if cfg!(windows) {
        bail!(
            "On Windows, install the Internet Archive CLI manually: `pip install internetarchive` \
             and make sure the Scripts directory containing ia.exe is on PATH."
        );
    }

    let pip_ok = Command::new("python3")
        .args(["-m", "pip", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if pip_ok {
        // `--user` first (safe for system Pythons); plain install as fallback
        // (needed inside virtualenvs, which reject --user).
        for args in [
            vec!["-m", "pip", "install", "--user", "internetarchive"],
            vec!["-m", "pip", "install", "internetarchive"],
        ] {
            println!("Trying `python3 {}`...", args.join(" "));
            match Command::new("python3").args(&args).status() {
                Ok(status) if status.success() => {
                    if let Some(bin) = find_ia_binary(None) {
                        println!("Installed Internet Archive CLI at {:?}", bin);
                        return Ok(bin);
                    }
                }
                _ => continue,
            }
        }
    }

    bail!(
        "Could not install the Internet Archive CLI automatically. Install it manually:\n  \
             pip install internetarchive   (or: pipx install internetarchive)\n  \
             then re-run `mediapack setup`."
    );
}

pub fn ensure_7z_engine(explicit: Option<&Path>, auto_setup: bool) -> Result<PathBuf> {
    if let Some(bin) = find_7z_binary(explicit) {
        return Ok(bin);
    }
    if auto_setup {
        println!("7-Zip (7zz/7z) was not found. Setting it up automatically...");
        return download_standalone_7z();
    }
    bail!("7-Zip not found. Run `mediapack setup`.");
}

pub fn ensure_ia_engine(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(bin) = find_ia_binary(explicit) {
        return Ok(bin);
    }
    println!("Internet Archive CLI (`ia`) not found. Installing it via pip...");
    install_ia_cli()
}

/// `mediapack setup`: install both engines (skipping `ia` with --skip-ia).
pub fn run_setup(
    force: bool,
    skip_ia: bool,
    seven_zip_explicit: Option<&Path>,
    ia_explicit: Option<&Path>,
) -> Result<()> {
    if force {
        download_standalone_7z()?;
    } else if let Some(existing) = find_7z_binary(seven_zip_explicit) {
        println!("7-Zip engine already available at {:?}", existing);
    } else {
        download_standalone_7z()?;
    }

    if !skip_ia {
        if !force {
            if let Some(existing) = find_ia_binary(ia_explicit) {
                println!(
                    "Internet Archive CLI (`ia`) already available at {:?}",
                    existing
                );
            } else {
                install_ia_cli()?;
            }
        } else if find_ia_binary(ia_explicit).is_none() {
            // No standalone binary to force-redownload; keep an existing install,
            // otherwise attempt a fresh pip install.
            install_ia_cli()?;
        }
    }
    Ok(())
}
