# 🔔 Due Dates, Reminders & Recurrence

> **TL;DR** — The **Due** page shows open items with a date or reminder grouped by urgency. Reminders are fired by the server scheduler, appear in the notification bell and can optionally trigger native browser notifications.

## 📅 The Due page

| Group | Meaning |
| :--- | :--- |
| 🔴 **Overdue** | The item's schedule anchor is before now. |
| 🟡 **Today** | Anchor is later today (local time). |
| 🔵 **Upcoming** | Anchor is after today. |

**Schedule anchor = due date if present, otherwise reminder.** That means a future due date keeps an item out of Overdue even if an earlier reminder already fired. The page refreshes its grouping every 30 seconds.

- Items are sorted earliest first within each group.
- Cards are the same as on Notes: open editor, toggle checklist, pin, done, badges.
- Archived, completed and deleted items are excluded.

## ⏰ Due date vs reminder

| Field | What it does |
| :--- | :--- |
| **Due** | Deadline used by the Due page grouping and by `item_due` automation rules. |
| **Reminder** | Timestamp that produces a notification when reached. |
| **Weekday repeat** | Repeats the reminder weekly on selected days at the same local clock time. |
| **Repeat** | `Daily` / `Weekly` / `Monthly` recurrence: completing the item creates the next occurrence. |

## 🔔 How reminders fire

```mermaid
sequenceDiagram
  participant S as Server scheduler (15s tick)
  participant DB as SQLite
  participant C as Web client (sync)
  S->>DB: find open, non-archived items with remind_at <= now
  S->>DB: insert notification (deduped per item + remind_at)
  S->>DB: if weekdays set, advance remind_at to next selected weekday
  C->>DB: GET/POST /api/sync
  C-->>C: bell unread badge + optional native browser notification
```

- Reminders fire on the server even when no browser tab is open.
- The bell in the top bar shows unread notifications; open it to **Mark read/unread** or **Mark all read**.
- The scheduler ticks every 15 seconds by default (`KERNOTE_SCHEDULER_INTERVAL_SECS`); a reminder fires on the next tick after its timestamp.
- **Browser notifications** are opt-in in [Settings](https://github.com/martinordovas/Kernote/wiki/Settings-Appearance-and-Notifications) and show native notifications for fresh unread notifications arriving while the app is open.

## 🔁 Weekday-repeating reminders

1. Add a **Reminder** in quick capture or the editor.
2. Pick one or more weekdays below the date field.
3. Save. The reminder is aligned to the next selected weekday and stored with your local UTC offset.
4. After each firing, the scheduler advances `remind_at` to the next selected weekday/time strictly after now and bumps the item version; other devices receive the new time via sync.

> [!TIP]
> Weekly weekday repeats continue until you clear the reminder, remove the weekdays, complete the item or archive it. For most workflows choose either a weekday repeat **or** a daily/weekly recurrence rather than combining both.

## 🔁 Recurring tasks

When you complete an item with **Repeat** set:

- The completed item stays `Done` in **Completed**.
- A **new open item** is created with copied title, body, labels/colors, checklist (unchecked) and recurrence.
- `due_at` and `remind_at` are each advanced by the recurrence interval until strictly after both the previous date and now — completing early advances one interval; completing late skips missed intervals.
- Completion rules run against the completed item; label rules do not re-fire for copied labels.

> [!NOTE]
> **Timekeeping:** timestamps are stored in UTC and weekday repeats use the fixed UTC offset captured when you set them. Around daylight-saving changes, a reminder/recurrence may drift by an hour; re-save the date/time or adjust after the clock change if you need exact local time.

## 🔗 Next

- [Automation Rules](https://github.com/martinordovas/Kernote/wiki/Automation-Rules) — `item_due` rules and notification actions.
- [Settings, Appearance & Notifications](https://github.com/martinordovas/Kernote/wiki/Settings-Appearance-and-Notifications)
- [Accounts & Sync](https://github.com/martinordovas/Kernote/wiki/Accounts-and-Sync)
