---
name: kernote-mobile
description: Modify the Kernote Flutter client (Android/iOS): Dart wire models, Drift persistence, the optimistic store/outbox port, sync loop, auth, notifications, or Material 3 views. Use when editing anything under mobile/.
---

# Kernote mobile (Flutter)

The Flutter app is a second client for the same OpenAPI contract (`openapi.json`) and `/api/sync` protocol as the Angular web app. Its offline engine is a **line-for-line port** of the web client: when semantics diverge, the port is wrong, not the docs.

## Files

- Wire models (hand-written, guarded by a contract test): `mobile/lib/core/models/`
- Contract freshness test: `mobile/test/contract_test.dart` (reads `../openapi.json`)
- SQLite persistence (Drift) + atomic `PersistPlan`: `mobile/lib/core/db/`
- Optimistic store, outbox, `applySync`, guest adoption: `mobile/lib/core/store/kernote_store.dart`
- Normalization mirroring Rust validation: `mobile/lib/core/store/item_utils.dart`
- Sync loop (debounce/poll/single-flight/retry/batching): `mobile/lib/core/sync/sync_service.dart`
- API client + editable server URL: `mobile/lib/core/api/`
- Optional accounts + secure token storage: `mobile/lib/core/auth/`
- Local reminder scheduling + fresh alerts: `mobile/lib/core/notifications/`
- English dictionary (mirrors `web/src/app/i18n/en.json`): `mobile/lib/core/i18n/strings.dart`
- Material 3 views: `mobile/lib/ui/`
- Service wiring: `mobile/lib/core/app_services.dart`
- CI job: `.github/workflows/ci.yml` (analyze + test + debug APK)

## Rules for changes

1. **Wire models are pinned to the contract.** Any change to Rust models/enums must update `mobile/lib/core/models/` so `flutter test` passes: `contract_test.dart` asserts enum values, serialization key sets (Item/ItemWrite), required fields, mutation ops, and rule trigger/action type tags against `openapi.json`. Never hand-edit `openapi.json`.
2. **The store is a port.** Sync semantics changes (outbox coalescing, `applySync` result resolution, cursor reset, adoption) must be mirrored here together with the web store and `docs/sync-and-rules.md`; see `.agents/skills/kernote-offline-sync/SKILL.md` for the reference semantics. Port the matching test scenarios from `web/src/app/core/kernote-store.spec.ts` into `mobile/test/store_test.dart`.
3. **UI never calls the API or SQLite directly.** Views call `KernoteStore` actions; only `SyncService`/`AuthService` use `ApiClient`. Guests are local-only.
4. Timestamps are the fixed-width UTC form (`YYYY-MM-DDTHH:MM:SS.mmmZ`) from `lib/core/util/time.dart` — never `DateTime.toIso8601String()` directly (it drops zero milliseconds).
5. Text limits are counted in Unicode code points via `lib/core/util/text.dart` (never `String.length`, which counts UTF-16 units); lone surrogates are replaced with U+FFFD.
6. All visible text goes in `mobile/lib/core/i18n/strings.dart` (same keys as the web dictionary); no literals in views.
7. Platform behavior: the Android build needs core-library desugaring (`com.android.tools:desugar_jdk_libs`) for `flutter_local_notifications`; reminder permissions are declared in the Android manifest and requested at runtime. iOS files are maintained but only buildable on macOS.
8. After changing `kernote_database.dart` (tables), run `dart run build_runner build --delete-conflicting-outputs` and commit the regenerated `.g.dart` file.
9. Launcher icons are generated, never hand-edited: the sources are the SVGs in `mobile/assets/icon/` (full-bleed master + adaptive foreground with safe-zone padding); after editing them, re-render both PNGs and run `dart run flutter_launcher_icons` (config in `pubspec.yaml`).

## Verify

```bash
cd mobile
flutter analyze
flutter test           # includes contract freshness against ../openapi.json
flutter build apk --debug   # optional; needs Android SDK + JDK 17
```
