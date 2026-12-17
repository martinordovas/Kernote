---
name: kernote-frontend-ui
description: Add or modify Kernote Angular views, components, Tailwind Material 3 styling, i18n dictionary strings, dark-mode tokens, or accessibility behavior. Use for work under web/src/app, web/src/app/i18n, or web/src/styles.css.
---

# Kernote Angular + Tailwind UI (Keep-inspired Material 3)

Stack: Angular 22 standalone, zoneless signals, `@if`/`@for`/`@switch`, OnPush, Tailwind CSS 4, semantic Material tokens, bundled DM Sans Variable.

## Files

- Shell/slim single-row top bar/top tab nav/floating bottom search dock (desktop)/mobile top-bar search/5-tab mobile nav/FAB/account button: `web/src/app/app.ts`, `app.html`
- Auth dialog (login/register/account): `web/src/app/features/auth/auth-dialog.ts`, `core/auth.service.ts`
- Routes + dictionary title keys: `web/src/app/app.routes.ts`, `core/title.strategy.ts`
- Providers/app initializer/service worker: `web/src/app/app.config.ts`
- Global tokens + component classes: `web/src/styles.css` (`@theme inline` semantic colors; `light-dark()` palette; `.btn*`, `.icon-btn`, `.field`, `.search-field`, `.card`, `.chip-*`, `.badge-*`, `.label-chip`, `.nav-link*`, `.tab-link*`, `.fab`, `.icon-tile*`, `.elevation-*`, `.notes-grid`, `.no-scrollbar`, `.collapse`/`.collapse-open`/`.collapse-enter`, `.list-enter`)
- Language dictionary: `web/src/app/i18n/en.json` (flat keys) + `core/i18n.service.ts` (`t`, dates, durations, rule summaries)
- Theme + accent: `core/theme.service.ts` (`data-theme` + `kernote.theme`, `data-accent` + `kernote.accent`; accents: emerald default, blue/ocean, violet, rose, amber; all pre-applied by the external `public/theme-init.js` script in `index.html`, kept external for the `script-src 'self'` CSP). Production builds also keep `optimization.styles.inlineCritical` disabled in `web/angular.json` so Angular does not emit its inline stylesheet-loader script (blocked by the same CSP); `npm run build` checks the built `index.html` for inline scripts. Each accent palette overrides the full surface ramp (background/cards/containers), on-surface/outline tones, primary/secondary/tertiary tokens, and updates `<meta name="theme-color">` to match the accent background.
- Native browser notifications (opt-in, test button, incoming sync notifications): `core/browser-notification.service.ts`
- Search query: `core/search.service.ts`
- Custom controls: `web/src/app/ui/select-field.ts`, `date-time-field.ts`, `weekday-picker.ts`, `label-color-picker.ts`
- Shared icons: `web/src/app/ui/icon.ts` (`<app-icon name="..." class="size-5" />`; add `@case` + `IconName` union)
- Views: `web/src/app/features/{notes,due,labels,rules,notifications,settings}/`
- State: inject `KernoteStore`, `ItemEditorService`; never call HTTP/IndexedDB from components.

## Strict conventions

- **No hardcoded UI text.** Every visible string, `aria-label`, `title`, placeholder, error message, empty state, and browser title key lives in `en.json`; call `i18n.t('key', params)`. `t()` is typed with `MessageKey`, so missing keys fail the build. Dynamic option arrays use `{ value, labelKey: MessageKey }`. Do not add fallback English literals in components; add dictionary keys (and remove unused keys).
- **No fixed palette classes** (`bg-white`, `text-stone-*`, `bg-emerald-*`, `text-red-*`, etc.). Use semantic tokens (`bg-surface`, `bg-surface-lowest`, `bg-surface-low`, `bg-surface-container`, `text-on-surface`, `text-on-surface-variant`, `text-primary`, `bg-primary-container`, `bg-secondary-container`, `bg-error-container`, `text-error`, `border-outline-variant`, `bg-scrim`). This keeps automatic dark mode and accent retinting working; any new surface/badge token must be overridden in every `:root[data-accent=...]` block.
- **Sync messages live only in Settings.** Never show sync status, pending counts, last-sync info, or retry/sync buttons in the header, nav, FAB, cards, or dialogs. `SettingsPageComponent` owns them; `SyncService` is injected there.
- **No under-the-hood explanations in normal UI.** Do not add copy about servers, JSON dictionaries, IndexedDB, sync internals, or background workers to user-facing screens. Technical details belong only inside the collapsed “Developer tools” disclosure in Settings (stats, local export, OpenAPI link).
- **Auth is optional.** Guests stay local-only; never trigger data API calls while signed out. Auth dialog is rendered at app root. Clear local account data on sign-out. New account-visible data must be scoped by user in the backend.
- **Sync status UX:** only in Settings; tone display is debounced (`SYNC_STATUS_DELAY_MS = 1500ms`) so fast syncs never flash `Syncing…`. Signed-out users see a “Sign in to sync” row instead of sync controls.
- **Browser notifications** are opt-in from Settings only (`BrowserNotificationService.enable()`); never request permission on load. Native notifications use `/favicon.svg`, tag by Kernote notification id, show via `ServiceWorkerRegistration.showNotification` when available and fall back to `new Notification`.
- **Navigation uses a top navbar, not a sidebar.** Desktop: one 64px top row with brand, centered tabs and actions, plus a floating bottom-center search dock. Mobile: top-bar expanding search and bottom 5-tab bar. All page containers are centered (`w-full` for Notes inside the centered `max-w-6xl` main; `mx-auto max-w-3xl` for Due/Labels/Rules/Settings). Chips must wrap label/count in separate spans with `gap-2` so counts never touch the label.
- **Keep/Material look:** rounded-3xl composer/settings cards, rounded-2xl note cards with `elevation-1` (no heavy borders), pill chips/buttons, tonal icon tiles, 28px dialog radius (`rounded-t-[28px] sm:rounded-[28px]`), bottom sheet on mobile / centered dialog on `sm+`, extended FAB only on `/notes`, `/due`, `/labels`.
- **Mobile-first layout:** header and main share a centered `max-w-6xl` container (`px-4 sm:px-6`). Desktop header is one 64px row: grid `1fr auto 1fr` (brand, centered tabs with short Due/Rules labels below `lg`, actions). Desktop search is a fixed bottom-center floating pill (`floating-search-field`, width `min(32rem, calc(100% - 22rem))`) so it never collides with the FAB; mobile search expands in the top bar. Bottom nav reserves `pb-36` main padding (`md:pb-28` for dock/FAB); 44px (`min-h-11`/`size-11`) touch targets; 16px inputs. Quick capture chips use a 2-column grid on mobile with a full-width Save button below, switching to one row with right-aligned Save on `sm+`; Settings Appearance content spans the full card content width (no narrow `max-w-*` column).
- **Never use native `<select>` or `<input type="date|time|datetime-local">`.** Use `app-select-field` (options `{ value, label }`) and `app-date-time-field` (local `YYYY-MM-DDTHH:mm` string). Both render their panels with the native Popover API (`popover="manual"`) in the top layer, so they escape dialog overflow/transforms; bind trigger IDs through `[controlId]` (not native `id` on the host) to avoid duplicate ids. Label colors use `app-label-color-picker` and weekday reminders use `app-weekday-picker`.
- Dialogs: backdrop click closes, inner section stops propagation, `HostListener('document:keydown.escape')`, `role="dialog" aria-modal="true" aria-labelledby`, body overflow lock in `ngOnInit`/`ngOnDestroy`, autofocus first field. Use `.backdrop-enter` + `.dialog-enter` (or `.sheet-enter`); page roots use `.page-enter` (animation transforms create containing blocks for fixed descendants — render fixed dialogs outside animated sections, ideally at app root).
- **Label colors:** stored per item in `label_colors` keyed by lowercase label; `KernoteStore.labelColors` derives the latest color per label and `applyLabelColor(label, color)` propagates changes across local items. Use `.label-chip[data-label-color]` tokens (accent-independent fixed palette).
- **Motion:** subtle keyframes live at the end of `styles.css` (`page-enter`, `card-enter`, `dialog-enter`, `sheet-enter`, `fab-enter`, `check-pop`, `badge-pop`, `menu-enter`, `collapse-enter`, `list-enter`, plus `fade-out`/`dialog-exit`/`sheet-exit`/`menu-exit`). Expanding panels/disclosures/cards use persistent `.collapse` + `[class.collapse-open]` wrappers (grid `0fr ↔ 1fr`, visibility hidden when closed); conditionally inserted editor fields use `.collapse-enter`; newly inserted rows use `.list-enter`. Dialogs/panels must animate both ways: set a `closing` signal, swap `*-enter` for `*-exit`, and delay parent removal/emit with `exitDelay(...)` from `ui/motion.ts`; popovers add `.menu-closing` and hide after `POPOVER_EXIT_MS`. Keep the `prefers-reduced-motion` override (exitDelay returns 0).
- Icons are inline SVG; add a new icon to `IconName` and an `@case` in `icon.ts`. No icon font/CDN.
- Fonts: DM Sans Variable (SIL OFL, deliberately not Roboto) is self-hosted via `web/public/fonts/dm-sans-latin*.woff2` + explicit `@font-face` rules at the top of `styles.css`, applied through `--app-font` on `html`, `body`, and inherited by form controls. Offline support requires `/fonts/*` in `ngsw-config.json`. Do not add a font CDN or fontsource package.

## Adding a view

1. Create `web/src/app/features/<area>/<name>-page.ts` with `OnPush`, `templateUrl` pointing to a sibling `<name>-page.html` file, `inject(I18nService)` and `inject(KernoteStore)`.
2. Add route in `app.routes.ts` with `title: 'titles.<name>'`; add its dictionary key and `titles.*` entry. Add `titles.<name>` to `en.json`.
3. Add navigation links in both the desktop top tab bar and mobile bottom bar (`app.html`) — both have 5 destinations (Notes, Due, Labels, Rules, Settings); if adding a destination, reconsider tab budget and keep FAB rules in `App.showFab`.
4. Add all strings to `en.json`; reuse `app-item-card` for note lists.
5. Add pure helpers/tests in `core/*.spec.ts`; run `cd web && npm test && npm run build && npm run check:api`.
6. Verify 500px/mobile and 1280px desktop layouts in light and dark (`data-theme` + Settings), keyboard focus states, and no hardcoded palette/text.

## Formatting

Prettier config: `web/.prettierrc`. `api.types.ts` and build outputs are in `.prettierignore` (generated files are never hand-edited). Production budget: initial < 600kB warning (1MB error); component styles < 4kB warning / 8kB error — prefer global classes.
