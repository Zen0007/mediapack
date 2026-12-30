//! mediapack — cross-platform 7-Zip wrapper with SHA-256 deduplication,
//! EXIF YYYY-MM grouping, and Telegram / Internet Archive sync.
//!
//! Thin entry point: all logic lives in the sibling modules.
//!
//! * `cli`       — clap command-line definitions
//! * `paths`     — well-known paths (app data dir, index, session, managed binaries)
//! * `index`     — persistent index.json (dedup entries, upload history, archives registry)
//! * `engines`   — discovery/download/setup of the 7zz and ia binaries
//! * `util`      — hashing, size parsing, EXIF date detection, formatting helpers
//! * `sevenzip`  — 7-Zip archive creation and extraction
//! * `pack`      — scan, deduplicate, group by YYYY-MM and pack
//! * `ia`        — Internet Archive upload/download
//! * `telegram`  — Telegram login/upload/download
//! * `list`      — the archives registry table (`mediapack list`)
//! * `stats`     — index statistics

mod cli;
mod engines;
mod ia;
mod index;
mod list;
mod pack;
mod paths;
mod sevenzip;
mod stats;
mod telegram;
mod util;

use anyhow::Result;
use clap::Parser;

use cli::{Cli, Commands};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Setup { force, skip_ia } => engines::run_setup(
            force,
            skip_ia,
            cli.seven_zip_bin.as_deref(),
            cli.ia_bin.as_deref(),
        ),
        Commands::Pack {
            input,
            output,
            size,
            password,
            level,
            index,
            auto_setup,
            dry_run,
        } => {
            let seven_zip_bin =
                engines::ensure_7z_engine(cli.seven_zip_bin.as_deref(), auto_setup)?;
            let index_path = match index {
                Some(p) => p,
                None => paths::default_index_path()?,
            };
            pack::run_pack(
                &seven_zip_bin,
                &input,
                &output,
                &size,
                password.as_deref(),
                level,
                index_path,
                dry_run,
            )
        }
        Commands::IaLogin { email, password } => {
            ia::run_ia_login(email.as_deref(), password.as_deref())
        }
        Commands::UploadIa {
            input,
            identifier,
            title,
            description,
            mediatype,
            retries,
            delete_after,
            index,
        } => {
            let ia_bin = engines::ensure_ia_engine(cli.ia_bin.as_deref())?;
            let index_path = match index {
                Some(p) => p,
                None => paths::default_index_path()?,
            };
            ia::run_upload_ia(
                &ia_bin,
                &input,
                &identifier,
                title.as_deref(),
                &description,
                &mediatype,
                retries,
                delete_after,
                index_path,
            )
        }
        Commands::DownloadIa {
            identifier,
            output,
            glob,
            extract,
        } => {
            let ia_bin = engines::ensure_ia_engine(cli.ia_bin.as_deref())?;
            ia::run_download_ia(
                &ia_bin,
                cli.seven_zip_bin.as_deref(),
                &identifier,
                &output,
                &glob,
                extract,
            )
        }
        Commands::TelegramLogin { api_id, api_hash } => {
            telegram::run_telegram_login(api_id, api_hash).await
        }
        Commands::UploadTelegram {
            input,
            tag,
            delete_after,
            index,
        } => {
            let index_path = match index {
                Some(p) => p,
                None => paths::default_index_path()?,
            };
            telegram::run_upload_telegram(&input, &tag, delete_after, index_path).await
        }
        Commands::DownloadTelegram {
            output,
            tag,
            filter,
            limit,
            extract,
            password,
        } => {
            telegram::run_download_telegram(
                cli.seven_zip_bin.as_deref(),
                &output,
                &tag,
                filter.as_deref(),
                limit,
                extract,
                password.as_deref(),
            )
            .await
        }
        Commands::List { month, search, index } => {
            let index_path = match index {
                Some(p) => p,
                None => paths::default_index_path()?,
            };
            list::run_list(&index_path, month.as_deref(), search.as_deref())
        }
        Commands::Stats { index } => {
            let index_path = match index {
                Some(p) => p,
                None => paths::default_index_path()?,
            };
            stats::run_stats(index_path)
        }
    }
}
