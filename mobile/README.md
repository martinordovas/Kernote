# Kernote mobile

Offline-first Flutter client for [Kernote](../README.md), talking to the same
OpenAPI contract (`openapi.json`) and `/api/sync` protocol as the Angular web
app. Android and iOS are supported from one codebase.

## Status

This is a v1 feature-complete client:

- **Full offline engine** — a Dart port of the web client's optimistic store:
  SQLite persistence (Drift), coalesced outbox, cursor-based incremental sync,
  server-wins conflict resolution, in-flight edit rebasing, compensating
  deletes, cursor-ahead resync, and guest data adoption on first sign-in.
- **Notes, Due, Labels, Rules, Notifications, Settings** — Material 3 UI with
  the same behavior as the web app (quick capture, item editor with weekday
  reminders/recurrence/label colors, rule DSL editor, notification center).
- **Optional accounts** — register/login/logout, email confirmation (resend +
  token paste for email links without deep links), session token in
  Keychain/Keystore, 401 recovery that preserves the local cache and outbox.
- **Local reminder notifications** — the next `remind_at` of every open,
  non-archived item is scheduled on-device, so reminders fire even when the
  app is closed; weekly reminders repeat by weekday/time. Fresh server
  notifications are shown as they arrive via sync.
- **Appearance** — system/light/dark theme and the five accent palettes,
  persisted locally and synced through account settings.
- **Self-hosted friendly** — the server URL is editable in Settings (defaults
  to `http://10.0.2.2:8787` on the Android emulator, `http://localhost:8787`
  elsewhere). Plain-HTTP local servers are allowed on both platforms.
- **Launcher icon** — generated for Android (legacy + adaptive) and iOS from
  `assets/icon/` by `flutter_launcher_icons` (see below).

## Requirements

- Flutter stable (developed against 3.50.x).
- A running [Kernote server](../docs/getting-started.md) reachable from the
  device (LAN IP, Tailscale, or the emulator host alias).

## Develop

```bash
cd mobile
flutter pub get
dart run build_runner build --delete-conflicting-outputs  # after schema/model edits
flutter analyze
flutter test
flutter run                # pick the connected device/emulator
```

## Contract freshness

The Dart wire models in `lib/core/models/` are hand-written and kept honest by
`test/contract_test.dart`, which asserts that every model's serialization keys
and every enum match `../openapi.json` (enum values, required fields, mutation
ops, and rule trigger/action type tags). CI runs this test, so a contract
change in Rust fails mobile tests until the Dart models catch up.

## Launcher icon

The app icon (a white note with a folded corner on Kernote green, matching the
web app's Material Symbols stroke style) lives as SVG sources in
`assets/icon/`: `icon.svg` is the full-bleed 1024×1024 master and
`icon_foreground.svg` the adaptive-icon glyph (already padded into the
launcher safe zone). To regenerate the Android mipmaps and the iOS AppIcon set
after editing the sources:

```bash
rsvg-convert -w 1024 -h 1024 assets/icon/icon.svg -o assets/icon/icon.png
rsvg-convert -w 1024 -h 1024 assets/icon/icon_foreground.svg -o assets/icon/icon_foreground.png
dart run flutter_launcher_icons
```

## Known limits (v1)

- **Reminder delivery is on-device scheduling, not push.** The server has no
  push/WebSocket channel yet; scheduling from `remind_at` covers reminders
  without a network dependency. Server-side changes (rule actions rescheduling
  an item, weekly `remind_at` advancement) are picked up on the next sync.
- **Email confirmation links** open the web app; paste the `#token=...` value
  into the account sheet on mobile (no deep link registered yet).
- **iOS builds** require macOS/Xcode; this repo's CI (Linux) only builds and
  tests the Android APK. The Dart code, Info.plist, and project files are
  platform-complete.
- Guests are local-only, exactly like the web app.

## Layout

| Path | Responsibility |
| --- | --- |
| `lib/core/models/` | Hand-written wire models mirroring `openapi.json` (guarded by `test/contract_test.dart`). |
| `lib/core/db/` | Drift SQLite schema + atomic `PersistPlan` wrapper (IndexedDB equivalent). |
| `lib/core/store/` | `KernoteStore` optimistic store + outbox coalescing + `applySync`, and `item_utils.dart` normalization mirroring Rust validation. |
| `lib/core/sync/` | `SyncService`: debounced pushes, 15s poll, single-flight, retry/backoff, cursor-ahead resync. |
| `lib/core/auth/` | Optional accounts, secure token storage, guest adoption, 401 recovery. |
| `lib/core/api/` | Dio client + editable server URL config. |
| `lib/core/notifications/` | Local notification bridge + reminder planner (pure `planReminders`). |
| `lib/core/i18n/` | English dictionary mirroring `web/src/app/i18n/en.json` + date/duration/rule summaries. |
| `lib/ui/` | Material 3 views per feature. |
