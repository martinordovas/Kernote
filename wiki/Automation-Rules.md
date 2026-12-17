# ⚡ Automation Rules

> **TL;DR** — A rule is **when** *(trigger)* **only if** *(AND conditions)* **then** *(one action)*. Rules run on the server and sync like notes; build them from the **Rules** tab.

## 🧭 Rules page

- **New rule** opens the rule editor dialog/bottom sheet.
- Each card summarizes **When / If / Then** in plain language.
- Use the toggle switch to pause/resume a rule.
- **Edit** opens the same editor; **Delete** asks for confirmation (existing notifications/run history stay).
- All rule edits work offline and are pushed through the sync outbox.

## 🧩 Rule anatomy

```text
┌──────────────────────────┐
│ WHEN   trigger           │
│ IF     all conditions    │  (AND — leave empty to match everything)
│ THEN   one action        │
└──────────────────────────┘
```

### When (triggers)

| Trigger | Fires when |
| :--- | :--- |
| ✅ **An item is completed** | A direct write (UI sync/REST) moves an item from not-done to `done`. |
| ⏰ **An item becomes due** | Scheduler sees an open, non-archived item with `due_at <= now`; fires once per due timestamp. |
| 🏷️ **A label is added** | A direct write introduces a label (case-insensitive), including item creation. |
| 🔁 **On a schedule** | At most once per `every_minutes` bucket while enabled (1–43,200 minutes). |

### Only if (conditions — all must pass)

| Condition | Matches |
| :--- | :--- |
| **Status** | `note`, `todo` or `done`. |
| **Pinned** | Item pinned / not pinned. |
| **Has due date** | Due date present / absent. |
| **Has reminder** | Reminder present / absent. |
| **Has label** | Item carries the label (case-insensitive). |
| **Text contains** | Text appears in the title **or body** (case-insensitive, max 100 chars). |

> [!NOTE]
> Schedule triggers do not evaluate conditions and only allow **Create a new note** or **Send a notification** actions.

### Then (actions)

| Action | Effect |
| :--- | :--- |
| 📅 **Reschedule** | Set due and/or reminder to `now + minutes` (1 minute–5 years); unspecified fields stay unchanged. |
| 👯 **Clone item** | Create a new open item copying title/body/labels/colors/checklist (checklist reset, optional new title/due/reminder). |
| ➕ **Create note** | Create a new item with title, optional body/labels/status/pin and optional relative due/reminder. |
| 🏷️ **Add label** | Add a label to the source item (no-op if present or at 20 labels). |
| 🗑️ **Remove label** | Remove a label case-insensitively (also removes its color from the item). |
| 📌 **Pin** | Set `pinned = true` on the source item. |
| 🔔 **Send notification** | Create an in-app notification; message supports `{{title}}`. Without a message it uses the source title/body or “Automation triggered.”. |

## 🍳 Recipes

| Rule name | When | If | Then |
| :--- | :--- | :--- | :--- |
| **Pin urgent** | Label `urgent` is added | — | Pin item |
| **Follow up work** | Item completed | Has label `work` | Clone item as “Follow-up”, due in 1440 minutes |
| **Due reminder** | Item becomes due | Has label `work` | Send notification “Due: `{{title}}`” |
| **Bump due** | Item becomes due | Has label `work` | Reschedule due in 30 minutes |
| **Hourly standup** | On schedule, every 60 min | — | Create “Standup notes” with label `work`, pinned, due in 60 min |
| **Clean up done** | Item completed | Has label `waiting` | Remove label `waiting` |

> [!TIP]
> **Order matters.** Multiple rules run in creation order. A `notify` rule created before a `reschedule` rule can notify first and then reschedule; a `reschedule` rule makes the item no longer due for later due rules in the same tick.

## 🧠 Good to know

- **Server-side evaluation:** completion and label rules run inside the direct write transaction; due and schedule rules run on the scheduler tick (default 15s).
- **No recursive loops:** rule actions never trigger completion or label-added rules, and labels added by rules do not fire label triggers.
- **Dedupe:** completion/label runs are keyed by trigger version; due rules once per due timestamp; schedule rules once per epoch-aligned bucket; notifications have unique dedupe keys.
- **Schedule timing:** `every_minutes` buckets are aligned to Unix epoch (for example daily = 00:00 UTC, not local midnight); missed buckets are not replayed.
- **Exact limits:** delays 1–2,628,000 minutes; rule name 1–120 chars; message 1–500 chars; condition text 1–100 chars.

For the full request/response schema and dedupe table, see the [sync & rules reference](https://github.com/martinordovas/Kernote/blob/develop/docs/sync-and-rules.md).

## 🔗 Next

- [Due Dates, Reminders & Recurrence](https://github.com/martinordovas/Kernote/wiki/Due-Dates-Reminders-and-Recurrence)
- [Labels & Colors](https://github.com/martinordovas/Kernote/wiki/Labels-and-Colors)
- [Accounts & Sync](https://github.com/martinordovas/Kernote/wiki/Accounts-and-Sync)
