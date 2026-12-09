# PocketLedger Roadmap & Pending Issues

Tracked issues for upcoming fixes and features beyond the `feat/profiles-ui-polish-and-fixes` PR.

## 1. [Bug] Fix iOS Xcode build (`xcodebuild` exit code 65) and package unsigned `.ipa` in CI
- **Labels**: `bug`, `ios`, `ci`
- **Context**: `ios-sim-build` failed in `xcodebuild` (exit code `65`) on run `48342352694` and queued out on `macos-latest` (`arm64`) on run `48355684278`.
- **Tasks**:
  - Pin an available macOS runner (`macos-15` or `macos-14`) and log `xcodebuild` linker diagnostics.
  - Verify all Apple system frameworks required by `winit` + `renderer-skia` (`CoreVideo`, `CoreMedia`, `ImageIO`, `UniformTypeIdentifiers`, etc.) in `ios/project.yml`.
  - Package an unsigned `PocketLedger.ipa` artifact for sideloading / Xcode testing.

## 2. [Feature] Native Android Share Sheet / Downloads access for CSV exports
- **Labels**: `enhancement`, `android`
- **Context**: On Android, `export_csv` currently writes `pocketledger_export.csv` to app-private internal storage (`internal_data_path()`), which isn't directly visible in the phone's Downloads/Files app.
- **Tasks**:
  - Expose a JNI/Intent Share Sheet or `MediaStore` Downloads export on Android (`FileProvider` + `ACTION_SEND`).
  - Surface the share/open action from the Settings tab.

## 3. [Feature] Recurring transactions & scheduled bill reminders
- **Labels**: `enhancement`, `core`, `ui`
- **Tasks**:
  - Add `Recurrence` (`None`, `Weekly`, `Monthly`) to `pocketledger-core` transactions.
  - Materialize due recurring entries automatically on app launch without duplicating already-generated periods.
  - Add recurrence selector chips in the Add/Edit Transaction modal.

## 4. [Feature] Profile PIN / biometric lock & profile rename UI
- **Labels**: `enhancement`, `security`, `ui`
- **Context**: Multi-profile switching (`Personal`, `Business`, etc.) is implemented in `feat/profiles-ui-polish-and-fixes`; next step is per-profile rename in UI and optional PIN / biometric unlock on mobile.
- **Tasks**:
  - Add an inline Rename Profile action in Settings.
  - Add hashed PIN storage and lock screen modal before accessing sensitive profiles.

## 5. [UI] Interactive calendar date picker & category spending chart
- **Labels**: `enhancement`, `ui`
- **Tasks**:
  - Replace manual `YYYY-MM-DD` typing in the Add/Edit modal with a tap-friendly calendar/day-stepper picker.
  - Add a visual donut/stacked spending chart on the Overview tab.
