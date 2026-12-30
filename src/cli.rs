//! clap command-line definitions for mediapack.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "mediapack",
    version,
    about = "Cross-platform 7-Zip wrapper with SHA-256 deduplication, EXIF YYYY-MM grouping, and Telegram / Internet Archive sync",
    after_help = "\
STORAGE RULES & LIMITS:
  * Telegram Saved Messages (Private):
      - Supports AES-256 + filename encryption (--password).
      - Max 2 GB per file -> pack with --size 1.9GB.
  * Internet Archive (Public):
      - Publicly visible to everyone; DOES NOT accept password-protected/encrypted archives.
      - Pack WITHOUT --password when uploading to Internet Archive.

WORKFLOW EXAMPLES:
  1. First-time engine setup (installs standalone 7zz & ia):
     mediapack setup

  2. Private Encrypted Backup -> Telegram Saved Messages:
     mediapack pack --input ~/Pictures --output ~/Backups_tg --size 1.9GB --password \"your-secret\"
     mediapack telegram-login --api-id 123456 --api-hash your_api_hash
     mediapack upload-telegram --input ~/Backups_tg --delete-after
     mediapack download-telegram --output ~/Restored_tg --extract --password \"your-secret\"

  3. Public Unencrypted Backup -> Internet Archive:
     mediapack ia-login          (one-time: enter your archive.org email + password)
     mediapack pack --input ~/PublicData --output ~/Backups_ia --size 20GB
     mediapack upload-ia --input ~/Backups_ia --identifier unique-item-id-2026 --title \"Public Backup\"
     mediapack download-ia --identifier unique-item-id-2026 --output ~/Restored_ia --extract

  4. List every packed archive with real/compressed sizes and where it is stored:
     mediapack list
     mediapack list --month 2026-12
     mediapack list --search photo.jpg

  5. Check deduplication index & upload history:
     mediapack stats"
)]
pub struct Cli {
    /// Optional explicit path to 7zz / 7z executable
    #[arg(long, global = true)]
    pub seven_zip_bin: Option<PathBuf>,

    /// Optional explicit path to Internet Archive `ia` executable
    #[arg(long, global = true)]
    pub ia_bin: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Detect or download standalone 7-Zip (7zz) and Internet Archive (ia) engines
    Setup {
        #[arg(long, default_value_t = false)]
        force: bool,
        #[arg(long, default_value_t = false)]
        skip_ia: bool,
    },
    /// Scan, deduplicate, group by YYYY-MM, and pack into standalone <= --size .7z archives
    Pack {
        #[arg(short, long)]
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// Max size per .7z file (use 1.9GB for Telegram, or 20GB+ for local/Internet Archive)
        #[arg(short, long, default_value = "1.9GB")]
        size: String,
        /// Optional AES-256 password + header encryption (for Telegram/local only; do NOT use for Internet Archive)
        #[arg(short, long)]
        password: Option<String>,
        /// Compression level for compressible files (0 = store, 1 = fast, 5 = normal, 9 = ultra)
        #[arg(short = 'l', long, default_value_t = 5)]
        level: u8,
        #[arg(long)]
        index: Option<PathBuf>,
        #[arg(long, default_value_t = true)]
        auto_setup: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Log in to your Internet Archive account once (stores S3 keys + cookies for `ia` uploads)
    IaLogin {
        /// Internet Archive account email (prompted if omitted)
        #[arg(long)]
        email: Option<String>,
        /// Internet Archive account password (prompted if omitted; visible while typing)
        #[arg(long)]
        password: Option<String>,
    },
    /// Upload unencrypted .7z file(s) publicly to Internet Archive via `ia`
    UploadIa {
        #[arg(short, long)]
        input: PathBuf,
        /// Globally unique Internet Archive identifier (https://archive.org<identifier>)
        #[arg(long)]
        identifier: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, default_value = "Media archive created with mediapack")]
        description: String,
        #[arg(long, default_value = "data")]
        mediatype: String,
        #[arg(long, default_value_t = 20)]
        retries: u32,
        #[arg(long, default_value_t = false)]
        delete_after: bool,
        #[arg(long)]
        index: Option<PathBuf>,
    },
    /// Download .7z file(s) from Internet Archive and optionally extract them
    DownloadIa {
        #[arg(long)]
        identifier: String,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value = "*.7z")]
        glob: String,
        #[arg(long, default_value_t = false)]
        extract: bool,
    },
    /// Authenticate your Telegram user account once (saves session for 2 GB file uploads/downloads)
    TelegramLogin {
        #[arg(long)]
        api_id: i32,
        #[arg(long)]
        api_hash: String,
    },
    /// Upload encrypted or unencrypted .7z file(s) privately to Telegram Saved Messages (max 2 GB/file)
    UploadTelegram {
        #[arg(short, long)]
        input: PathBuf,
        #[arg(long, default_value = "mediapack")]
        tag: String,
        #[arg(long, default_value_t = false)]
        delete_after: bool,
        #[arg(long)]
        index: Option<PathBuf>,
    },
    /// Download .7z file(s) from Telegram Saved Messages, verify SHA-256, and optionally extract
    DownloadTelegram {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value = "mediapack")]
        tag: String,
        /// Optional filename substring filter (e.g. "2026-12" or "2026-12_part01.7z")
        #[arg(long)]
        filter: Option<String>,
        #[arg(long, default_value_t = 500)]
        limit: usize,
        #[arg(long, default_value_t = false)]
        extract: bool,
        #[arg(short, long)]
        password: Option<String>,
    },
    /// List every packed archive with real (R) / compressed (C) sizes and where it is stored
    List {
        /// Only show archives from this Year-Month (e.g. 2026-12)
        #[arg(long)]
        month: Option<String>,
        /// Substring filter: matches archive names, storage destinations, or contained file paths
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        index: Option<PathBuf>,
    },
    /// Show statistics from the persistent SHA-256 deduplication index
    Stats {
        #[arg(long)]
        index: Option<PathBuf>,
    },
}
