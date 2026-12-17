# 🔄 Accounts & Sync

> **TL;DR** — Kernote is fully usable as a guest. Signing in adds optional incremental sync across devices and syncs appearance settings too. Offline edits are queued and pushed automatically when the server is reachable.

## 👤 Guest mode vs account

| | Guest | Signed in |
| :--- | :--- | :--- |
| Storage | Browser IndexedDB only | IndexedDB + server SQLite |
| Notes/rules/settings | Local only | Sync across devices |
| Reminders & automations | Local items; server rules require account sync | Server scheduler runs rules/reminders |
| Network requests | None for data | `GET/POST /api/sync` |

On first sign-in/register, local guest notes, rules and appearance preferences are **adopted** into the account (queued as new upserts, cursor reset to 0, notifications dropped). Explicit **Sign out** flushes pending changes first (refuses if they cannot sync), then clears the local account cache.

## 🔐 Creating an account & email confirmation

1. Click **Sign in** in the navbar → **Create account** tab.
2. Enter optional name, email, password + repeat password (min 8 characters).
3. After registration the dialog stays open on the account view:
   - **Email confirmed** badge if verified.
   - Otherwise a **Confirm your email** notice with **Resend confirmation email**.
4. Locally, open Mailpit at <http://127.0.0.1:8026> (or your configured SMTP inbox) and click the confirmation link.
   - Links look like `https://…/verify-email#token=...`; the token is in the URL fragment (never sent to servers/logs) and is stripped from the address bar after reading.
   - Tokens are single-use, hashed in SQLite and expire after 24 hours.
5. Unconfirmed accounts can still sign in; resending replaces the pending token.

> [!NOTE]
> Auth endpoints are rate-limited (`429` + `Retry-After`). If you see “Too many attempts”, wait a few minutes. Login also performs a dummy password check for unknown emails so timing does not reveal whether an account exists.

## 🔄 How sync works

```mermaid
sequenceDiagram
  participant U as UI
  participant S as KernoteStore (IndexedDB)
  participant Y as SyncService
  participant A as /api/sync
  U->>S: edit/complete/delete
  S->>S: optimistic signals + coalesced outbox entry
  Y->>A: POST { since, mutations }
  A-->>Y: results + changed entities + new cursor
  Y->>S: applySync (resolve results, merge server state)
  S-->>U: signals refresh
```

- **Everything starts locally:** actions update signals and write entity + outbox atomically to IndexedDB before any network call.
- **Outbox coalesces:** one pending mutation per entity (`item:id`, `rule:id`, `notification:id`, `settings:settings`).
- **All data endpoints require `Authorization: Bearer <token>`**; the token is stored in `localStorage`. Guests never call data endpoints.
- **Polling/triggers:** debounced push after local edits (350ms); lightweight pull poll every 15s while the tab is visible; focus/visibility/online triggers; manual **Sync now** in Settings.
- **Retries:** transient errors (network/408/429/5xx) retry with exponential backoff (2s→30s). Permanent 4xx errors stop automatic retries/polling and show the error detail in Settings until you press **Sync now**, make a new edit, reconnect or re-authenticate.
- **Batching:** pushes at most 500 mutations and ~1 MiB of UTF-8 payload per request (server hard limit 16 MiB).

## ⚔️ Conflicts & offline changes

Kernote uses optimistic concurrency with **server-wins** conflicts:

- Each entity has a `version`; offline edits carry the last version they saw.
- If you edit the same item on two devices, the outdated write returns `conflict` and the server's current entity replaces the stale local state.
- If you edit while an earlier push is in flight, the newer local edit is preserved and rebased onto the authoritative server version for the next push.
- Deletes are tombstones (`deleted_at`) that sync to other devices; deleting a brand-new item queues an idempotent delete so a lost create response cannot resurrect it.
- If the server database is replaced/reset, a cursor-ahead error triggers a full snapshot resync.

## 🕒 Session expired (401)

If your session expires or is revoked:

- The local cache and pending outbox are **preserved** — your unsynced changes are not deleted.
- A notice asks you to sign in again as the same email; the email field is prefilled.
- Signing back into the **same account** resumes syncing without resetting versions/cursor.
- Signing into a **different account** is rejected while preserved data exists, preventing one account's notes from being uploaded to another.

## 🚪 Signing out

Open the account dialog (avatar/initials or **Sign in** when guest) → **Sign out**:

- If pending changes exist, Kernote tries to sync first; if they still remain, sign-out is blocked with a message.
- Otherwise the session token is revoked server-side (best effort) and the local cache/outbox is cleared.

## 🔗 Next

- [Settings, Appearance & Notifications](https://github.com/martinordovas/Kernote/wiki/Settings-Appearance-and-Notifications)
- [Offline & PWA](https://github.com/martinordovas/Kernote/wiki/Offline-and-PWA)
- [Sync & rules reference](https://github.com/martinordovas/Kernote/blob/develop/docs/sync-and-rules.md)
