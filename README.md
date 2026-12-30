# mediapack

**Cross-platform media archiver: pack your files into size-limited `.7z` archives with SHA-256 deduplication and automatic YYYY-Month grouping — then sync them to Telegram Saved Messages (private) or the Internet Archive (public), and always know what is stored where.**

mediapack is a single Rust binary that turns a folder of photos, videos and documents into a tidy, dated archive collection you can back up off-site with one command per step.

---

## What it does

1. **Scans** an input folder recursively and hashes every file with **SHA-256**.
2. **Deduplicates** — files that were already packed in a previous run (or duplicated within the same run) are skipped automatically.
3. **Groups files by Year-Month** (`2026-11`, `2026-12`, …) using **EXIF dates** for photos (`DateTimeOriginal` → `DateTimeDigitized` → `DateTime`, falling back to the file's modified time).
4. **Packs** each group into standalone `.7z` archives, each limited to your `--size` (default `1.9GB`, sized for Telegram's 2 GB limit), optionally **AES-256 encrypted with encrypted headers** (`--password`).
5. **Uploads** the archives where you want:
   - **Telegram Saved Messages** — private, supports encrypted archives, max 2 GB per file.
   - **Internet Archive** — public, unencrypted archives only.
6. **Tracks everything** in a persistent `index.json`: every file ever archived (for dedup), every upload (never re-uploads the same archive), and an **archives registry** with real vs. compressed size and the live storage location of every archive.
7. **Restores** it all later: download from Telegram/Internet Archive, **verify SHA-256**, and extract — including decrypting with the same password.

## Quick start

```bash
# Build (Rust toolchain required) — or grab a release binary
cargo build --release

# One-time engine setup:
#   - downloads a standalone 7-Zip (7zz) engine, no system 7-Zip needed
#   - installs the Internet Archive CLI (`ia`) via pip if missing
mediapack setup

# One-time account logins:
mediapack telegram-login --api-id 123456 --api-hash your_api_hash   # private
mediapack ia-login                                                  # public (prompts for email + password)
```

See the accounts section below for where to get the Telegram credentials.

## The three workflows

**A. Private encrypted backup → Telegram Saved Messages**

```bash
mediapack pack --input ~/Pictures --output ~/Backups_tg --size 1.9GB --password "your-secret"
mediapack upload-telegram --input ~/Backups_tg --delete-after
# ...later, on any machine:
mediapack download-telegram --output ~/Restored_tg --extract --password "your-secret"
# Download EVERYTHING (all tagged .7z files), then extract with password:
mediapack download-telegram --output ~/Restored_tg --extract --password "your-secret"

# Download ONE specific archive, no extraction:
mediapack download-telegram --output ~/Restored_tg --filter "2026-12_part01.7z"

# Download one whole month (all its parts), then extract:
mediapack download-telegram --output ~/Restored_tg --filter "2026-12" --extract --password "your-secret"

# If you packed with a custom tag, include it — otherwise nothing matches:
mediapack download-telegram --output ~/Restored_tg --tag mytag --filter "2026-12"
```

**B. Public unencrypted backup → Internet Archive**

```bash
mediapack pack --input ~/PublicData --output ~/Backups_ia --size 20GB          # NO --password!
mediapack upload-ia --input ~/Backups_ia --identifier my-unique-item-2026 --title "Public Backup"
# ...later:
mediapack download-ia --identifier my-unique-item-2026 --output ~/Restored_ia --extract
```

**C. Local archive only (no cloud)**

```bash
mediapack pack --input ~/Media --output ~/Backups --size 20GB
mediapack list
```

## `mediapack list` — know what is stored where

Every packed archive is recorded in the registry with its **R**eal (unpacked) size, **C**ompressed size, ratio, and storage destination — updated automatically when an archive is uploaded, even if the local file is deleted with `--delete-after`:

```text
ARCHIVE            | DATE (YYYY-MM) |   R (REAL) |   C (COMP) | RATIO | WHERE STORED
-------------------+----------------+------------+------------+-------+----------------------------------------
2026-11_part01.7z  | 2026-11        |  19.85 GB |  19.72 GB | 99.3% | telegram:saved_messages:msg_4821
2026-12_part01.7z  | 2026-12        |   1.89 GB |   1.81 GB | 95.8% | telegram:saved_messages:msg_4822
2026-12_part02.7z  | 2026-12        | 842.10 MB | 810.45 MB | 96.2% | local:/home/mrizan/Backups_tg/2026-12_part02.7z
-------------------+----------------+------------+------------+-------+----------------------------------------
TOTAL (3 archives) |                |  22.58 GB |  22.34 GB | 98.9% |

```

Filter it down with `--month 2026-12` or search by archive name, destination, or any file **inside** the archives (`--search photo.jpg`).

## Command reference

| Command | What it does |
|---|---|
| `setup` | Download standalone 7-Zip (7zz) and install the `ia` CLI (pip). `--force`, `--skip-ia` |
| `pack` | Scan, dedup, group by YYYY-MM, pack into `--size`-limited `.7z` parts. `--password`, `-l` level 0–9, `--dry-run`, `--index` |
| `list` | Archives registry table (see above). `--month`, `--search` |
| `stats` | Index statistics: files, sizes and counts per Year-Month |
| `telegram-login` | One-time Telegram login (phone + code, 2FA-aware). `--api-id`, `--api-hash` |
| `upload-telegram` | Upload `.7z` files to Saved Messages (private, ≤ 2 GB each), caption contains tag + SHA-256. `--tag`, `--delete-after` |
| `download-telegram` | Download + SHA-256-verify + extract. `--tag`, `--filter`, `--limit`, `--extract`, `--password` |
| `ia-login` | One-time Internet Archive login; saves S3 keys + cookies to `~/.config/internetarchive/ia.ini`. `--email`, `--password` |
| `upload-ia` | Upload `.7z` files publicly to an IA item. `--identifier`, `--title`, `--description`, `--mediatype`, `--retries`, `--delete-after` |
| `download-ia` | Download + checksum-verify + extract. `--identifier`, `--glob`, `--extract` |

Global options: `--seven-zip-bin <PATH>` / `--ia-bin <PATH>` to use your own binaries, `--index <PATH>` to override the index location.

## Accounts you need (one-time, outside mediapack)

| Backend | Account | Where |
|---|---|---|
| Telegram (private) | Your own Telegram account + an app's `api_id`/`api_hash` | https://my.telegram.org → *API development tools* |
| Internet Archive (public) | Free archive.org account | https://archive.org → sign up |

No account or credentials are needed for local-only use (`pack` + `list`).

## Where your data lives

| What | Where |
|---|---|
| Dedup index + archives registry + upload history | `<local data dir>/mediapack/index.json` (`~/.local/share/mediapack` on Linux, `%LOCALAPPDATA%\mediapack` on Windows) |
| Telegram session (login) | `<local data dir>/mediapack/telegram.session` + `telegram_creds.json` |
| Internet Archive credentials | `~/.config/internetarchive/ia.ini` (chmod `600`, the standard `ia` CLI location) |
| Managed 7zz engine | `<local data dir>/mediapack/bin/7zz` |

Delete the index if you want a fresh start; everything else is rebuildable from your `.7z` files.

## Storage rules & limits

- **Telegram Saved Messages (private)**: supports AES-256 + filename encryption (`--password`); **max 2 GB per file** → pack with `--size 1.9GB`.
- **Internet Archive (public)**: archives are **publicly visible to everyone**; it **does not accept password-protected/encrypted archives** → pack WITHOUT `--password`.
- Files larger than `--size` are skipped with a warning (they'd never fit in an archive part).
- Already-compressed media (jpg, png, mp4, mp3, zip, …) is stored with level 0 instead of pointlessly re-compressing.

## Safety & privacy notes

- The dedup index stores **file paths and hashes only**, no file contents.
- Telegram uploads go to **your own Saved Messages** — private to you.
- Internet Archive items are **public and crawled**; only upload material you are comfortable making public.
- `--delete-after` deletes the local `.7z` only *after* a verified successful upload.

## Requirements

- Linux, macOS or Windows. To build: a Rust toolchain (`cargo build --release`). At runtime mediapack manages everything else (7zz is downloaded, `ia` is pip-installed, `tar` is used on unix).
- No system 7-Zip installation required.

---

*mediapack v0.3.0 — single binary, no background services, your data stays yours.*
