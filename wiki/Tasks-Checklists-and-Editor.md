# ✅ Tasks, Checklists & Editor

> **TL;DR** — Click a card's text (or the **New note** button) to open the editor. Notes and tasks are one unified record: status, dates, checklist, labels, colors and recurrence all live on the same item.

## ✏️ Opening the editor

- **Edit an item:** click its title/body on any card (Notes or Due).
- **Create an item:** click **New note** (FAB or button) and fill the fields.
- **Close:** backdrop click, `Esc`, or **Cancel**; **Add note / Save** commits your changes.
- **Delete:** click the trash button (edit mode) and confirm **Delete**.

The editor is a centered dialog on desktop and a bottom sheet on mobile.

## 🧱 Editor fields

| Section | What you can edit |
| :--- | :--- |
| **Title** | Optional single-line title (max 200 characters). |
| **Note** | Optional body text (up to 20,000 characters). |
| **Status** | Segmented control: **Note**, **To-do**, **Done**. Note is disabled when a due date or reminder exists. |
| **Due** | Local date/time picker for the due date. |
| **Reminder** | Local date/time picker for the reminder, plus weekday repeat chips. |
| **Repeat** | `Does not repeat`, `Daily`, `Weekly`, `Monthly` (enabled once a due date or reminder exists). |
| **Labels** | Add comma-separated labels; remove with the × button; click a color swatch to color a label. |
| **Checklist** | Add lines, edit text inline, toggle done, remove entries. |
| **Organize** | **Pin to top** and **Archive** checkboxes. |

> [!NOTE]
> **Automatic rules in the editor**
> - Adding a due date or reminder promotes a **Note** to **To-do**.
> - Clearing both dates switches the item back to note territory and disables repeat.
> - An item needs a title, body or at least one checklist line to save.

## ✅ Status & completion

```mermaid
stateDiagram-v2
  [*] --> Note
  Note --> Todo: add due date / reminder or mark Task
  Todo --> Done: toggle done checkbox
  Done --> Todo: uncheck
  Todo --> Note: clear both dates and set Note
```

- A card shows the done checkbox only for `todo` / `done` items.
- Completing a task with **Repeat** creates the next open occurrence automatically (new item); the completed one stays in **Completed**.
- Completing/archiving stops future reminders and due rules for that item.

## ☑️ Checklists

- Each line has a stable id, text (max 500 characters) and `done` flag.
- Card previews show the first 4 lines; toggle them directly from the card.
- Editor saves collapse whitespace, drop blank lines and limit to 100 entries.
- Completing a repeating item resets every checklist line to unchecked on the next occurrence.

## 🏷️ Labels & colors in the editor

- Labels are case-insensitively unique, trimmed, leading `#` stripped, sorted alphabetically; up to 20 labels per item.
- The color picker offers 8 palette colors plus **No color**.
- Changing a label color in the editor propagates to **every local item carrying that label**, keeping badges consistent offline.
- Removing a label removes its color from that item.

## 🔄 Repeat behavior

| Option | When you complete the item |
| :--- | :--- |
| `Does not repeat` | Nothing new is created. |
| `Daily` | New open item with due/reminder advanced +1 day (until after now). |
| `Weekly` | Advanced +1 week. |
| `Monthly` | Advanced +1 calendar month (day clamped by month end). |

The next occurrence copies title, body, labels, colors, checklist text and recurrence; checklist **done** flags reset, and pin/archive reset to off. See [Due Dates, Reminders & Recurrence](https://github.com/martinordovas/Kernote/wiki/Due-Dates-Reminders-and-Recurrence) for reminders and weekday repeats.

## 🔗 Next

- [Due Dates, Reminders & Recurrence](https://github.com/martinordovas/Kernote/wiki/Due-Dates-Reminders-and-Recurrence)
- [Automation Rules](https://github.com/martinordovas/Kernote/wiki/Automation-Rules)
