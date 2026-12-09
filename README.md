# PocketLedger

A 100% Pure Rust cross-platform **Personal Expense & Budget Tracker** built with **Slint** (`1.19.1`) for **Android**, **iOS**, and **Desktop**.

PocketLedger helps you track daily income and expenses, monitor monthly spending limits per category, measure your savings rate, search and filter your transaction history, switch currencies, and export your ledger to CSV — all stored locally on your device with zero cloud dependency.

---

## Screenshots

| Overview | Activity & Search | Category Budgets |
| :---: | :---: | :---: |
| <img src="docs/screenshots/01_overview.png" width="240" alt="Overview tab" /> | <img src="docs/screenshots/02_activity.png" width="240" alt="Activity tab" /> | <img src="docs/screenshots/03_budgets.png" width="240" alt="Budgets tab" /> |

| Settings & Export | Add / Edit Transaction |
| :---: | :---: |
| <img src="docs/screenshots/04_settings.png" width="240" alt="Settings tab" /> | <img src="docs/screenshots/05_edit_modal.png" width="240" alt="Edit transaction modal" /> |

---

## What It Does

- **Monthly Overview & Savings Rate**: Shows net balance, total income vs. total spending, monthly budget progress bar (remaining or over-budget), savings rate badge, top spending categories, and recent entries for the selected month or all time.
- **Full Activity Log & Live Filtering**: Search across transaction titles, categories, and notes in real time, filter by `All`, `Expenses`, or `Income`, tap any row to edit it, or remove entries with one tap.
- **Per-Category Budget Tracking**: Color-coded progress bars for Food & Dining, Housing, Transport, Utilities, Shopping, Health, Entertainment, and Other, with an inline monthly limit editor and amber/rose warning states (`>= 80%` / `> 100%`).
- **Multi-Currency Integer Accounting**: Supports **USD (`$`)**, **EUR (`€`)**, **GBP (`£`)**, **INR (`₹`)**, and **JPY (`¥`)** using exact integer minor-unit arithmetic (cents/yen) so there are no floating-point rounding errors.
- **Local-First Atomic Storage & CSV Export**: Persists data atomically (`write temp + rename`) to `ledger.json` on the device and exports RFC-4180 compliant `pocketledger_export.csv` files.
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

## Get the Android APK

1. Open the [**Releases**](https://github.com/YashrajMiyatra/pocketledger/releases/latest) page in this repository (also listed under **Releases** on the right sidebar).
2. Download **`PocketLedger-debug.apk`** directly onto your Android phone and tap it to install.

*(You can also download it from the **Actions** tab → latest **CI** run → **Artifacts** → **`PocketLedger-Android-APK`**.)*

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
