//! Internet Archive login (`ia-login`), upload (`ia upload`) and download (`ia download`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use chrono::Local;

use crate::engines::{ensure_7z_engine, find_ia_binary};
use crate::index::{load_index, mark_archive_stored, save_index, UploadedArchive};
use crate::sevenzip::extract_7z_archive;
use crate::util::{compute_sha256, prompt_line};

/// Log in to the Internet Archive account once: exchange email + password for
/// S3 keys and session cookies, and write them to the same config file the
/// `ia` CLI reads (`$IA_CONFIG_FILE`, else `~/.config/internetarchive/ia.ini`,
/// legacy `~/.config/ia.ini` or `~/.ia`).
pub fn run_ia_login(email: Option<&str>, password: Option<&str>) -> Result<()> {
    let email = match email {
        Some(e) if !e.trim().is_empty() => e.trim().to_string(),
        _ => prompt_line("Enter your Internet Archive email: ")?,
    };
    let password = match password {
        Some(p) if !p.trim().is_empty() => p.trim().to_string(),
        _ => prompt_line("Enter your Internet Archive password: ")?,
    };
    if email.is_empty() || password.is_empty() {
        bail!("email and password must not be empty");
    }

    // Same protocol as `ia configure` (internetarchive's config.get_auth_config):
    // POST form-encoded email/password to the xauthn login service.
    println!("Authenticating {} against Internet Archive...", email);
    let resp = ureq::post("https://archive.org/services/xauthn/?op=login")
        .set("User-Agent", "mediapack-rust-cli")
        .send_form(&[("email", email.as_str()), ("password", password.as_str())])
        .map_err(|e| anyhow::anyhow!("failed to reach the Internet Archive login endpoint: {}", e))?;

    let j: serde_json::Value = resp
        .into_json()
        .context("failed to parse the Internet Archive login response")?;

    if j["success"].as_bool() != Some(true) {
        let reason = j["values"]["reason"]
            .as_str()
            .or_else(|| j["error"].as_str())
            .unwrap_or("unknown error");
        let msg = match reason {
            "account_not_found" => "Account not found, check your email and try again.".to_string(),
            "account_bad_password" => "Incorrect password, try again.".to_string(),
            other => format!("Authentication failed: {}", other),
        };
        bail!("{}", msg);
    }

    let access = j["values"]["s3"]["access"]
        .as_str()
        .context("login response did not include an S3 access key")?;
    let secret = j["values"]["s3"]["secret"]
        .as_str()
        .context("login response did not include an S3 secret key")?;
    let cookie_user = j["values"]["cookies"]["logged-in-user"].as_str().unwrap_or("");
    let cookie_sig = j["values"]["cookies"]["logged-in-sig"].as_str().unwrap_or("");
    let screenname = j["values"]["screenname"].as_str().unwrap_or("");

    let config_path = resolve_ia_config_path()?;
    write_ia_ini(
        &config_path,
        access,
        secret,
        cookie_user,
        cookie_sig,
        screenname,
    )?;

    println!("Internet Archive login successful{}!", {
        if screenname.is_empty() {
            String::new()
        } else {
            format!(" (logged in as {})", screenname)
        }
    });
    println!("S3 keys + cookies saved to {:?}", config_path);
    println!("`mediapack upload-ia` is now ready to use.");

    if find_ia_binary(None).is_none() {
        println!("Hint: the `ia` CLI (needed for uploads/downloads) is not installed yet. Run `mediapack setup` or `pip install internetarchive`.");
    }

    Ok(())
}

/// Resolve where the `ia` CLI reads its credentials from, mirroring
/// internetarchive's `parse_config_file` search order:
/// `$IA_CONFIG_FILE` → `$XDG_CONFIG_HOME/internetarchive/ia.ini`
/// → `~/.config/ia.ini` → `~/.ia`; falls back to the XDG path when none exists.
fn resolve_ia_config_path() -> Result<PathBuf> {
    if let Some(env_file) = std::env::var_os("IA_CONFIG_FILE") {
        return Ok(PathBuf::from(env_file));
    }

    let home = dirs::home_dir().context("could not determine home directory")?;
    let xdg_config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty() && p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));

    let candidates = [
        xdg_config_home.join("internetarchive").join("ia.ini"),
        home.join(".config").join("ia.ini"),
        home.join(".ia"),
    ];
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.to_path_buf());
        }
    }

    Ok(candidates[0].clone())
}

/// Write the credentials INI exactly in the format the `ia` CLI parses.
fn write_ia_ini(
    path: &Path,
    access: &str,
    secret: &str,
    cookie_user: &str,
    cookie_sig: &str,
    screenname: &str,
) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }

    let mut ini = String::new();
    ini.push_str("[s3]\n");
    ini.push_str(&format!("access = {}\n", access));
    ini.push_str(&format!("secret = {}\n", secret));
    ini.push('\n');
    ini.push_str("[cookies]\n");
    ini.push_str(&format!("logged-in-user = {}\n", cookie_user));
    ini.push_str(&format!("logged-in-sig = {}\n", cookie_sig));
    ini.push('\n');
    ini.push_str("[general]\n");
    ini.push_str(&format!("screenname = {}\n", screenname));

    fs::write(path, ini)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_ini_the_ia_cli_parses() {
        let path = std::env::temp_dir().join(format!("mediapack_test_{}.ia.ini", std::process::id()));
        write_ia_ini(&path, "AKEY", "SKEY", "user@example.com", "sig123", "screeny").unwrap();

        let content = fs::read_to_string(&path).unwrap();
        let expected = "[s3]\naccess = AKEY\nsecret = SKEY\n\n[cookies]\nlogged-in-user = user@example.com\nlogged-in-sig = sig123\n\n[general]\nscreenname = screeny\n";
        assert_eq!(content, expected);
        let _ = fs::remove_file(&path);
    }
}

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
