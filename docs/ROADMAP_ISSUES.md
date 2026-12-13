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

## Upcoming Ideas
- **Custom user categories & category icons**: Create, rename, and color-code custom spending categories beyond the built-in 10.
- **Biometric unlock & encrypted backups**: Fingerprint/Face ID unlock bridge on Android/iOS and passphrase-encrypted `.plbak` exports.
- **Android Storage Access Framework (SAF) file picker**: Interactive OS file chooser when picking external CSV/JSON files to import.
