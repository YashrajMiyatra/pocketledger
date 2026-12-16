# PocketLedger

A 100% Pure Rust cross-platform **Personal Expense & Budget Tracker** built with **Slint** (`1.19.1`) for **Android**, **iOS**, and **Desktop**.

PocketLedger helps you track daily income and expenses, monitor monthly spending limits per category, measure your savings rate, search and filter your transaction history, switch currencies, and export your ledger to CSV — all stored locally on your device with zero cloud dependency.

---

## Screenshots

| Overview | Activity & Search | Category Budgets |
| :---: | :---: | :---: |
| <img src="docs/screenshots/01_overview.png" width="240" alt="Overview tab" /> | <img src="docs/screenshots/02_activity.png" width="240" alt="Activity tab" /> | <img src="docs/screenshots/03_budgets.png" width="240" alt="Budgets tab" /> |

| Settings & Export | Light Theme | Sign In & Sign Up |
| :---: | :---: | :---: |
| <img src="docs/screenshots/04_settings.png" width="240" alt="Settings tab" /> | <img src="docs/screenshots/07_light_overview.png" width="240" alt="Light theme Overview" /> | <img src="docs/screenshots/06_auth.png" width="240" alt="Sign In and Sign Up screen" /> |

---

## What It Does

- **Brand Identity & Adaptive Light/Dark Theme**: Features the custom PocketLedger wallet-ledger launcher icon (Android adaptive + iOS AppIcon) and top bar / auth emblem, plus persistent **Auto (Device) / Light / Dark** appearance modes synced with your phone's OS theme and a one-tap **Hide Balances** privacy toggle.

- **Monthly Overview, Spending Breakdown & 4-Month Trend**: Shows net balance, income vs. spending, overall budget progress, segmented category spending chart, a 4-month cashflow comparison bar chart, tappable top spending categories, and recent entries.
- **Full Activity Log, Category Filter & Undo Delete**: Filter by `All`, `Expenses`, or `Income`, tap category filter chips (or tap a category on Overview), search titles/categories/notes in real time, tap any row to edit, or delete with an in-app **Undo** banner.
- **Interactive Calendar Picker & Recurring Schedules Manager**: Pick dates via `-1 day` / `Today` / `+1 day` or the 6×7 calendar popup, schedule `One-time`, `Weekly`, or `Monthly` entries, and review or stop active recurring rules in Budgets.
- **Per-Category Budgets, Custom Categories & Savings Goals**: Track built-in and user-created custom expense/income categories (with color swatches, inline rename, budgets, analytics breakdown, and CSV/SQLite sync) plus long-term **Savings Goals** with progress bars and one-tap deposits.
- **Multi-Profile Ledgers, PIN & Biometric Lock**: Create, switch, rename, and delete isolated profiles (`Personal`, `Business`, etc.) protected by an optional salted SHA-256 PIN plus native **Fingerprint / Face ID** unlock on Android (`BiometricPrompt`) and iOS (`LocalAuthentication`).
- **Multi-Currency Integer Accounting**: Supports **USD (`$`)**, **EUR (`€`)**, **GBP (`£`)**, **INR (`₹`)**, and **JPY (`¥`)** using exact integer minor-unit arithmetic.
- **Backup, Restore & Embedded SQLite Database**: Persists data in an embedded SQLite database (`pocketledger.db` via `rusqlite`, automatically migrating legacy JSON ledgers), includes a **Sign In / Create Account** page with Guest Mode & Google OAuth hook, exports RFC-4180 CSV or full JSON backups (directly saving to `Downloads/PocketLedger` and opening Android's Share Sheet), and imports CSV/JSON backups.
- **Validated Input**: Rejects empty titles, zero/negative amounts, invalid decimal places (e.g. decimals for `JPY`), and invalid calendar dates including leap-year checks (`YYYY-MM-DD`).

---

## Architecture

- [`crates/pocketledger-core`](crates/pocketledger-core): Pure-Rust domain model, currency parser/formatter, date validation, analytics & category breakdowns, atomic JSON persistence, and CSV exporter.
- [`crates/pocketledger-app`](crates/pocketledger-app): Pure-Rust Slint mobile UI (`ui/theme.slint`, `ui/components.slint`, `ui/app.slint`) with:
  - Desktop entry point (`src/main.rs`)
  - Android `NativeActivity` entry (`android_main` in `src/lib.rs`)
  - iOS entry (`pocketledger_ios_main` in `src/lib.rs`)
  - Headless screenshot renderer (`examples/render_screenshots.rs`)
- [`android/`](android): Android `NativeActivity` manifest, launcher icons (`mipmap-*`), Gradle config, and `cargo-ndk` build script.
- [`ios/`](ios): XcodeGen (`project.yml`), `Info.plist`, `Assets.xcassets`, `main.m`, and `build_rust.sh` linking `libpocketledger_app.a`.
- [`.github/workflows/ci.yml`](.github/workflows/ci.yml): Automated CI running Linux tests/Clippy, Android APK builds (`PocketLedger-Android-APK`), and macOS iOS Simulator builds.

---

## Get the Mobile Builds (Android & iOS)

1. Open the [**Releases**](https://github.com/YashrajMiyatra/pocketledger/releases/latest) page in this repository (also listed under **Releases** on the right sidebar).
2. **Android**: Download **`PocketLedger-debug.apk`** directly onto your Android phone and tap it to install.
3. **iOS**: Download **`PocketLedger-unsigned.ipa`** and sideload it with AltStore, Sideloadly, or Xcode signing on macOS.

*(You can also download **`PocketLedger-Android-APK`** and **`PocketLedger-iOS-IPA`** from the **Actions** tab → latest **CI** run → **Artifacts**.)*

---

## Running Locally (Desktop Preview & Tests)

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p pocketledger-app --bin pocketledger
```

To regenerate the README screenshots:

```bash
cargo run -p pocketledger-app --example render_screenshots docs/screenshots
```

## Building Manually for Android

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
./android/build_rust.sh
cd android && gradle assembleDebug
```

## Building for iOS (macOS + Xcode)

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
brew install xcodegen
cd ios && xcodegen generate
open PocketLedger.xcodeproj
```
