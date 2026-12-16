# PocketLedger Roadmap & Issues

## Completed Milestones (`PR #1` & `PR #8`)
- [x] **Multi-profile support (`#1`)**: Isolated per-profile ledgers (`Personal`, `Business`, etc.) & Undo Delete banner.
- [x] **iOS Xcode build & `.ipa` packaging (`#2`)**: `macos-15` CI build, frameworks & unsigned `PocketLedger-unsigned.ipa`.
- [x] **Android Share Sheet & Downloads export (`#3`)**: Native `MediaStore.Downloads` + `ACTION_SEND` chooser via JNI.
- [x] **Recurring transactions (`#4`)**: `None` / `Weekly` / `Monthly` recurrence with automatic materialization.
- [x] **Profile PIN lock & inline rename (`#5`, `#6`)**: Salted SHA-256 PIN lock screen & inline rename in Settings.
- [x] **Interactive calendar picker & spending breakdown (`#7`)**: 6×7 calendar popup & segmented Overview bar.
- [x] **Backup/Restore, Cashflow Trend & Savings Goals**: Full JSON backup/restore, CSV import, 4-month Overview trend chart, and Savings Goals tracker.
- [x] **Recurring Schedules Manager & Category Filter**: View active Weekly/Monthly schedules with 1-tap `Stop` / `Check Due`, plus horizontal Activity category chips and tappable Overview category bars.
- [x] **Native Biometric Unlock (`Android` + `iOS`)**: Fingerprint / Face ID unlock via `BiometricPrompt` (Android) and `LocalAuthentication` (iOS) with PIN fallback and `Lock Now` control.
- [x] **Embedded SQLite Database & Account Auth UI**: Unified `pocketledger.db` (`rusqlite` bundled) with automatic legacy JSON migration, Email Sign Up / Sign In page, Guest Mode, and Google OAuth configuration hook.
- [x] **Custom Categories & Color Customization**: Create, rename, color-code, and delete custom Expense/Income categories synced across SQLite, CSV export/import, Activity filters, Budgets, and Overview analytics.
- [x] **Launcher Logo, Adaptive Dark/Light Theme & Privacy Settings**: Fixed Android adaptive vector/round launcher icons + in-app PocketLedger emblem, added **Auto (Device) / Light / Dark** theme mode synced to OS night/day settings, **Hide Balances** privacy toggle, and About footer in Settings.
- [x] **Settings Menu Redesign, View Options & UI Polish**: Collapsible Settings accordion (`Appearance & View Options`, `Profiles & Security`, `Currency, Budget & Categories`, `Data, Backup & Reset`), persistent **Comfortable / Compact** row density, **Show Overview Charts** toggle, **Activity Sort** (`Newest`/`Highest`/`Oldest`), dedicated **Log Out / Switch Account** controls, 3-way Budgets tab switcher, and Overview quick `+ Expense` / `+ Income` buttons.

## Upcoming Ideas
- **Live Cloud Sync & Google OAuth PKCE (Phase 2)**: Wire Supabase / Google OAuth Client ID and cross-device cloud sync across Android, iOS, and Desktop.
- **Android Storage Access Framework (SAF) file picker**: Interactive OS file chooser when picking external CSV/JSON files to import.
