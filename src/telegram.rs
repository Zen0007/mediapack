//! Telegram Saved Messages integration: login, upload and download.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use chrono::Local;
use grammers_client::types::{Downloadable, InputMessage, Media};
use grammers_client::{Client, Config, SignInError};
use grammers_session::Session;
use indicatif::{ProgressBar, ProgressStyle};
use serde::{Deserialize, Serialize};

use crate::engines::ensure_7z_engine;
use crate::index::{load_index, mark_archive_stored, save_index, UploadedArchive};
use crate::paths::{app_data_dir, telegram_creds_path, telegram_session_path};
use crate::sevenzip::extract_7z_archive;
use crate::util::{compute_sha256, prompt_line};

#[derive(Debug, Serialize, Deserialize)]
struct TelegramCreds {
    api_id: i32,
    api_hash: String,
}

pub async fn run_telegram_login(api_id: i32, api_hash: String) -> Result<()> {
    let data_dir = app_data_dir()?;
    fs::create_dir_all(&data_dir)?;

    let session_path = telegram_session_path()?;
    let creds_path = telegram_creds_path()?;

    let client = Client::connect(Config {
        session: Session::load_file_or_create(&session_path)?,
        api_id,
        api_hash: api_hash.clone(),
        params: Default::default(),
    })
    .await
    .context("failed to connect to Telegram MTProto servers")?;

    if !client.is_authorized().await? {
        let phone =
            prompt_line("Enter your phone number (international format, e.g. +62812...): ")?;
        let token = client
            .request_login_code(&phone)
            .await
            .context("failed to request Telegram login code")?;

        let code = prompt_line("Enter the login code sent to your Telegram app: ")?;
        match client.sign_in(&token, &code).await {
            Ok(_) => {}
            Err(SignInError::PasswordRequired(password_token)) => {
                let hint = password_token.hint().unwrap_or("none");
                let pwd =
                    prompt_line(&format!("Enter your 2FA cloud password (hint: {}): ", hint))?;
                client
                    .check_password(password_token, pwd.trim())
                    .await
                    .context("invalid 2FA password")?;
            }
            Err(e) => return Err(e.into()),
        }
    }

    client.session().save_to_file(&session_path)?;
    let creds = TelegramCreds { api_id, api_hash };
    fs::write(&creds_path, serde_json::to_string_pretty(&creds)?)?;

    println!(
        "Telegram login successful! Session saved to {:?}",
        session_path
    );
    Ok(())
}

pub async fn run_upload_telegram(
    input: &Path,
    tag: &str,
    delete_after: bool,
    index_path: PathBuf,
) -> Result<()> {
    if !input.exists() {
        bail!("upload target {:?} does not exist", input);
    }

    let session_path = telegram_session_path()?;
    let creds_path = telegram_creds_path()?;
    if !session_path.exists() || !creds_path.exists() {
        bail!("Telegram is not configured yet. Run `mediapack telegram-login --api-id <ID> --api-hash <HASH>` first.");
    }

    let creds: TelegramCreds = serde_json::from_str(&fs::read_to_string(&creds_path)?)?;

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

    let tg_max_bytes = 2 * 1024 * 1024 * 1024u64;

    println!("Connecting to Telegram Saved Messages...");
    let client = Client::connect(Config {
        session: Session::load_file(&session_path)?,
        api_id: creds.api_id,
        api_hash: creds.api_hash,
        params: Default::default(),
    })
    .await
    .context("failed to connect to Telegram")?;

    if !client.is_authorized().await? {
        bail!("Telegram session expired. Run `mediapack telegram-login` again.");
    }

    let me = client.get_me().await?;
    let mut index = load_index(&index_path)?;

    println!(
        "Found {} .7z archive(s). Uploading privately to Saved Messages...",
        targets.len()
    );

    for archive_path in targets {
        let archive_name = archive_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("archive.7z")
            .to_string();

        let size_bytes = fs::metadata(&archive_path)?.len();
        if size_bytes > tg_max_bytes {
            eprintln!(
                "Skipping {} ({:.2} GB): exceeds Telegram's 2 GiB per-file limit. Re-pack with --size 1.9GB.",
                archive_name,
                size_bytes as f64 / 1_000_000_000.0
            );
            continue;
        }

        let archive_hash = compute_sha256(&archive_path)?;
        if let Some(prev) = index.uploaded_archives.get(&archive_hash) {
            println!(
                "Skipping {} (already uploaded to {} on {})",
                archive_name, prev.destination, prev.uploaded_at
            );
            continue;
        }

        let spinner = ProgressBar::new_spinner();
        spinner.set_style(
            ProgressStyle::default_spinner()
                .template("[{elapsed_precise}] {spinner:.cyan} {msg}")
                .unwrap(),
        );
        spinner.enable_steady_tick(std::time::Duration::from_millis(120));
        spinner.set_message(format!(
            "Uploading {} ({:.2} MB) to Saved Messages...",
            archive_name,
            size_bytes as f64 / 1_000_000.0
        ));

        let uploaded = client
            .upload_file(&archive_path)
            .await
            .with_context(|| format!("failed to upload {} to Telegram", archive_name))?;

        let caption = format!(
            "#{} | {}\nSHA-256: {}\nSize: {} bytes",
            tag, archive_name, archive_hash, size_bytes
        );

        let sent = client
            .send_message(&me, InputMessage::text(caption).document(uploaded))
            .await
            .with_context(|| format!("failed to send document message for {}", archive_name))?;

        spinner.finish_with_message(format!(
            "Uploaded {} (Telegram message ID: {})",
            archive_name,
            sent.id()
        ));

        mark_archive_stored(
            &mut index,
            &archive_name,
            &archive_hash,
            &format!("telegram:saved_messages:msg_{}", sent.id()),
        );

        index.uploaded_archives.insert(
            archive_hash.clone(),
            UploadedArchive {
                destination: format!("telegram:saved_messages:msg_{}", sent.id()),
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

    client.session().save_to_file(&session_path)?;
    println!("All Telegram uploads complete!");
    Ok(())
}

pub async fn run_download_telegram(
    seven_zip_bin: Option<&Path>,
    output: &Path,
    tag: &str,
    filter: Option<&str>,
    limit: usize,
    extract: bool,
    password: Option<&str>,
) -> Result<()> {
    let session_path = telegram_session_path()?;
    let creds_path = telegram_creds_path()?;
    if !session_path.exists() || !creds_path.exists() {
        bail!("Telegram is not configured yet. Run `mediapack telegram-login` first.");
    }

    let creds: TelegramCreds = serde_json::from_str(&fs::read_to_string(&creds_path)?)?;
    fs::create_dir_all(output)?;

    println!("Connecting to Telegram Saved Messages...");
    let client = Client::connect(Config {
        session: Session::load_file(&session_path)?,
        api_id: creds.api_id,
        api_hash: creds.api_hash,
        params: Default::default(),
    })
    .await
    .context("failed to connect to Telegram")?;

    let me = client.get_me().await?;
    let mut messages = client.iter_messages(&me);
    let tag_marker = format!("#{}", tag);
    let mut scanned = 0usize;
    let mut downloaded_files: Vec<PathBuf> = Vec::new();

    while let Some(msg) = messages.next().await? {
        if scanned >= limit {
            break;
        }
        scanned += 1;

        let text = msg.text();
        if !text.contains(&tag_marker) {
            continue;
        }

        if let Some(Media::Document(doc)) = msg.media() {
            let file_name = doc.name().to_string();
            if !file_name.ends_with(".7z") {
                continue;
            }
            if let Some(flt) = filter {
                if !file_name.contains(flt) {
                    continue;
                }
            }

            let expected_sha256 = text
                .lines()
                .find_map(|l| l.strip_prefix("SHA-256: "))
                .map(|s| s.trim().to_string());

            let dest_path = output.join(&file_name);
            let spinner = ProgressBar::new_spinner();
            spinner.set_style(
                ProgressStyle::default_spinner()
                    .template("[{elapsed_precise}] {spinner:.cyan} {msg}")
                    .unwrap(),
            );
            spinner.enable_steady_tick(std::time::Duration::from_millis(120));
            spinner.set_message(format!("Downloading {} from Saved Messages...", file_name));

            let downloadable = Downloadable::Media(Media::Document(doc));
            client
                .download_media(&downloadable, &dest_path)
                .await
                .with_context(|| format!("failed to download {}", file_name))?;

            if let Some(expected) = expected_sha256 {
                let actual = compute_sha256(&dest_path)?;
                if actual != expected {
                    bail!(
                        "SHA-256 mismatch on {}: expected {}, got {}",
                        file_name,
                        expected,
                        actual
                    );
                }
                spinner.finish_with_message(format!(
                    "Downloaded & verified {} (SHA-256 OK)",
                    file_name
                ));
            } else {
                spinner.finish_with_message(format!("Downloaded {}", file_name));
            }

            downloaded_files.push(dest_path);
        }
    }

    client.session().save_to_file(&session_path)?;

    if downloaded_files.is_empty() {
        println!(
            "No matching .7z archives found in the last {} Saved Messages with tag '{}'.",
            scanned, tag_marker
        );
        return Ok(());
    }

    if extract {
        let sz_bin = ensure_7z_engine(seven_zip_bin, true)?;
        let extract_dir = output.join("extracted");
        downloaded_files.sort();
        for arch in &downloaded_files {
            println!("Extracting {:?} -> {:?}...", arch, extract_dir);
            extract_7z_archive(&sz_bin, arch, &extract_dir, password)?;
        }
        println!("All archives extracted to {:?}", extract_dir);
    }

    Ok(())
}
