# 🏷️ Labels & Colors

> **TL;DR** — Labels are lightweight tags on items. Use them to filter Notes, browse the Labels directory, trigger automation rules and color-code cards with 8 palette colors.

## ➕ Adding labels

| Where | How |
| :--- | :--- |
| Quick capture | Expand **Labels**, type comma-separated values (for example `work, errands`), optionally pick a color per label. |
| Item editor | Type a label and press `Enter` or **Add**; remove with ×; click a color swatch to color it. |

Label rules:

- Leading `#` is stripped automatically (`#work` → `work`).
- Case-insensitively unique; the first spelling is kept (`Work` and `work` → one label).
- Up to **20 labels** per item, each up to **32 characters**, sorted alphabetically.
- Whitespace is collapsed; control characters are rejected by the server.

## 🏷️ Labels directory

Open **Labels** from the top tabs (desktop) or bottom bar (mobile):

- Shows a card per label derived from **non-archived** items, with the number of notes carrying it.
- Click a label card to open **Notes** filtered to that label (`/notes?label=...`).
- Label counts on Notes chips match the same non-archived source.

## 🎨 Colors

Choose from the 8-color palette:

| Color | Swatch name |
| :--- | :--- |
| 🔴 | Red |
| 🟠 | Orange |
| 🟡 | Amber |
| 🟢 | Green |
| 🩵 | Teal |
| 🔵 | Blue |
| 🟣 | Violet |
| 🌹 | Rose |

Plus **No color** to clear.

> [!TIP]
> Label colors are presentation hints stored on items. Changing a label's color in quick capture/editor propagates the color to **all local items with that label**, and the most recently updated colored item defines the global badge color synced across devices.

## ⚡ Labels + automation

Labels are not just filters — they are automation triggers and conditions:

- **Trigger:** `label_added` fires when a direct write introduces a label (including creation).
- **Conditions:** rules can require a label or react on labels added/removed by rule actions.

Example rules:

- Pin anything with `#urgent` added.
- When a `#work` task is completed, create a follow-up due tomorrow.
- Remove `#waiting` when a task is completed.

See [Automation Rules](https://github.com/martinordovas/Kernote/wiki/Automation-Rules).

## 🔗 Next

- [Notes & Quick Capture](https://github.com/martinordovas/Kernote/wiki/Notes-and-Quick-Capture)
- [Tasks, Checklists & Editor](https://github.com/martinordovas/Kernote/wiki/Tasks-Checklists-and-Editor)
- [Automation Rules](https://github.com/martinordovas/Kernote/wiki/Automation-Rules)
