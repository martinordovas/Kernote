# 📝 Notes & Quick Capture

> **TL;DR** — Type a thought in the composer, optionally add a task/reminder/checklist/label, and press **Save** (or `Ctrl/Cmd + Enter`). Cards update instantly and work offline.

## 🧩 The Notes page

```text
┌──────────────────────────────────────────────────────────┐
│  Quick capture                                           │
│  Take a note…                                            │
│  [Task] [Reminder] [Checklist] [Labels]        [ Save ]  │
├──────────────────────────────────────────────────────────┤
│  [All 12] [#work 4] [#home 3] [Archived 2]              │
├──────────────────────────────────────────────────────────┤
│  ┌─ note card ─────────┐  ┌─ task card ─────────┐       │
│  │ Title / body        │  │ ☑ checklist preview  │       │
│  │ #label  🔔 reminder │  │ 📌 pin · 📅 due      │       │
│  └─────────────────────┘  └─────────────────────┘       │
└──────────────────────────────────────────────────────────┘
```

| Area | What it does |
| :--- | :--- |
| ➕ **New note FAB** | Visible on Notes, Due and Labels (desktop bottom-right, mobile above the tab bar); opens the full editor. |
| 🔍 **Search** | Desktop: floating bottom search dock. Mobile: magnifier in the top bar. Searches title, body, labels and checklist text. |
| 🏷️ **Filter chips** | `All`, one chip per label with a count, and `Archived` when you have archived notes. |
| 📌 **Pin** | Pinned cards sort first; tap the pin button on a card. |
| ✅ **Done checkbox** | Only shown on `todo` and `done` items; quick toggles completion. |
| 📂 **Completed** | Done items live in a collapsible section at the bottom of Notes; archived items appear under the **Archived** filter. |

## ⚡ Quick capture

1. **Write** in the composer. A title is optional.
2. Expand any chip you need:

| Chip | What it adds |
| :--- | :--- |
| **Task** | Marks the new note as a `todo`; adds the done checkbox to its card. |
| **Reminder** | Pick a local date/time with the custom picker; optionally choose weekdays to repeat weekly. Adding a reminder automatically makes it a task. |
| **Checklist** | Add checklist lines one by one; press `Enter` in the field to add. |
| **Labels** | Comma-separated labels (max 20); pick a color per label when previewing. |

3. Press **Save** or `Ctrl/Cmd + Enter`. The composer clears and focuses the note field again.

> [!TIP]
> **Reminder weekdays:** when you pick days, the reminder time snaps to the next selected weekday at that local time. Leave weekdays empty for a one-time reminder.

## 🃏 Note cards

- **Title + body** — click anywhere on the text to open the editor.
- **Checklist preview** — first 4 entries are interactive; **+N more** opens the editor.
- **Badges** — due date, reminder (with weekday summary), recurrence and colored labels; overdue badges turn red.
- **Pin button** — pins/unpins on the top-right of the card.
- **Card checkbox** — appears only for tasks; done cards show a strikethrough and move to **Completed**.

> [!NOTE]
> New notes created from quick capture start as **Note** unless you enable **Task**, add a reminder, or add a date. Dated items are automatically promoted to tasks in the editor.

## 🗂️ Archive & filters

- Open the **Archived** chip to see archived notes. Archiving hides an item from the main stream, Due view, label counts and reminder/due rules.
- Click a label chip to filter Notes to that label; the filter is stored in the URL (`?label=...`), so you can bookmark or share it.
- `Archived` uses `?archived=1`.
- If nothing matches, use **Clear filters** in the empty state.

## 🔗 Next

- [Tasks, Checklists & Editor](https://github.com/martinordovas/Kernote/wiki/Tasks-Checklists-and-Editor)
- [Labels & Colors](https://github.com/martinordovas/Kernote/wiki/Labels-and-Colors)
- [Offline & PWA](https://github.com/martinordovas/Kernote/wiki/Offline-and-PWA)
