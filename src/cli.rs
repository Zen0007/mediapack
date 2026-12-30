//! clap command-line definitions for mediapack.

use clap::builder::styling::{AnsiColor, Effects, Styles};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

const CLAP_STYLING: Styles = Styles::styled()
    .header(AnsiColor::BrightYellow.on_default().effects(Effects::BOLD))
    .usage(AnsiColor::BrightGreen.on_default().effects(Effects::BOLD))
    .literal(AnsiColor::BrightCyan.on_default().effects(Effects::BOLD))
    .placeholder(AnsiColor::BrightWhite.on_default());

#[derive(Parser)]
#[command(
    name = "mediapack",
    version,
    styles = CLAP_STYLING,
    about = "\x1b[1;36mCross-platform 7-Zip wrapper\x1b[0m with SHA-256 deduplication, EXIF YYYY-MM grouping, and Telegram / Internet Archive sync",
    after_help = "\
\x1b[1;33mSTORAGE RULES & LIMITS:\x1b[0m
  \x1b[1;36m• Telegram Saved Messages (Private):\x1b[0m
      - Supports AES-256 + filename encryption (\x1b[32m--password\x1b[0m).
      - Max \x1b[1;33m2 GB\x1b[0m per file -> pack with \x1b[32m--size 1.9GB\x1b[0m.
  \x1b[1;35m• Internet Archive (Public):\x1b[0m
      - Publicly visible to everyone; \x1b[1;31mDOES NOT accept password-protected/encrypted archives.\x1b[0m
      - Pack \x1b[1;31mWITHOUT --password\x1b[0m when uploading to Internet Archive.

\x1b[1;33mWORKFLOW EXAMPLES:\x1b[0m
  \x1b[1;37m1. First-time engine setup (installs standalone 7zz & ia):\x1b[0m
     \x1b[36m$ mediapack setup\x1b[0m

  \x1b[1;37m2. Private Encrypted Backup -> Telegram Saved Messages:\x1b[0m
     \x1b[36m$ mediapack pack --input ~/Pictures --output ~/Backups_tg --size 1.9GB --password \"your-secret\"\x1b[0m
     \x1b[36m$ mediapack telegram-login --api-id 123456 --api-hash your_api_hash\x1b[0m
     \x1b[36m$ mediapack upload-telegram --input ~/Backups_tg --delete-after\x1b[0m
     \x1b[36m$ mediapack download-telegram --output ~/Restored_tg --extract --password \"your-secret\"\x1b[0m

  \x1b[1;37m3. Public Unencrypted Backup -> Internet Archive:\x1b[0m
     \x1b[36m$ mediapack pack --input ~/PublicData --output ~/Backups_ia --size 20GB\x1b[0m
     \x1b[36m$ mediapack upload-ia --input ~/Backups_ia --identifier unique-item-id-2026 --title \"Public Backup\"\x1b[0m
     \x1b[36m$ mediapack download-ia --identifier unique-item-id-2026 --output ~/Restored_ia --extract\x1b[0m

  \x1b[1;37m4. List every packed archive with real/compressed sizes and where it is stored:\x1b[0m
     \x1b[36m$ mediapack list\x1b[0m
     \x1b[36m$ mediapack list --month 2026-12\x1b[0m
     \x1b[36m$ mediapack list --search photo.jpg\x1b[0m

  \x1b[1;37m5. Check deduplication index & upload history:\x1b[0m
     \x1b[36m$ mediapack stats\x1b[0m"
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
