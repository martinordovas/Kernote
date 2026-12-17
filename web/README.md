# Kernote web

Angular 22 (standalone, zoneless, signals) + Tailwind CSS 4 + IndexedDB offline-first client. See the [documentation hub](../docs/README.md), [development guide](../docs/development.md), [`docs/architecture.md`](../docs/architecture.md), and the [Kernote Wiki](https://github.com/martinordovas/Kernote/wiki) for user guides.

## Commands

```bash
npm install                 # .npmrc sets legacy-peer-deps for openapi-typescript
npm start                   # http://localhost:4300, proxies /api -> http://127.0.0.1:8787
npm test                    # Vitest (utils + optimistic store/outbox/sync application)
npm run build               # production build -> dist/web/browser (includes ngsw service worker)
npm run generate:api        # regenerate src/app/core/api.types.ts from ../openapi.json
npm run check:api           # verify generated types are current
```

Run the backend first: `cargo run -p kernote-server` from the repository root.

## Structure

- `src/app/core/`: generated `api.types.ts`, aliases `api.models.ts`, `api.client.ts`, `kernote-db.ts` (IndexedDB), `kernote-store.ts` (optimistic signals + outbox + `applySync`), `sync.service.ts`, `item-utils.ts`, `editor.service.ts`.
- `src/app/features/`: `notes/` (page, quick capture, item card, global editor), `due/`, `labels/`, `rules/` (page + rule editor), `notifications/`.
- `src/app/ui/icon.ts`: inline stroke icon component.
- `src/styles.css`: Tailwind import + shared component classes (buttons, fields, cards, chips, nav links).
- `proxy.conf.json`: dev `/api` proxy to the Rust server.
- `ngsw-config.json`: precaches only the app shell; API responses are never cached by the service worker.

## Offline behavior

IndexedDB (`kernote`) is the immediate local source. Edits update signals immediately, persist atomically with a coalesced outbox mutation, and sync via `/api/sync` (`GET` pull when idle, `POST` push+pull when pending). Production builds register a service worker so the app opens without the network; pending changes push when the server is reachable again. In development (`ng serve`) the service worker is disabled.
