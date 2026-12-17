import {
  alignReminderWeekday,
  codePointLength,
  fromLocalInput,
  itemNextDate,
  itemScheduleAnchor,
  normalizeItemWrite,
  parseLabels,
  sanitizeWellFormedDeep,
  toLocalInput,
  truncateChars,
  wellFormedText,
  writeFromItem,
} from './item-utils';
import type { Item } from './api.models';

describe('item-utils', () => {
  it('parses, cleans, deduplicates, and sorts labels', () => {
    expect(parseLabels(' #Work, errands, work ,  home ')).toEqual(['errands', 'home', 'Work']);
    expect(parseLabels('', ['b', 'A'])).toEqual(['A', 'b']);
  });

  it('normalizes item writes like the server', () => {
    const normalized = normalizeItemWrite({
      title: '  My   title \n ',
      body: '  hello\r\nworld  ',
      labels: ['#Work', 'work', 'home'],
      checklist: [
        { id: 'a', text: '  one  ', done: false },
        { id: 'b', text: '   ', done: false },
      ],
      due_at: '2026-12-20T10:00:00.000Z',
    });
    expect(normalized.title).toBe('My title');
    expect(normalized.body).toBe('hello\nworld');
    expect(normalized.labels).toEqual(['home', 'Work']);
    expect(normalized.checklist).toEqual([{ id: 'a', text: 'one', done: false }]);
    expect(normalized.status).toBe('todo');
    expect(normalized.pinned).toBe(false);
    expect(normalized.recurrence).toBe('none');
  });

  it('prunes label colors and aligns weekday reminders', () => {
    const normalized = normalizeItemWrite({
      body: 'standup',
      labels: ['Work', 'Home'],
      label_colors: { WORK: 'blue', Home: 'rose', missing: 'red' },
      remind_at: '2026-12-16T08:30:00.000Z',
      remind_weekdays: ['fri', 'mon', 'fri'],
      remind_utc_offset_minutes: 60,
    });
    expect(normalized.label_colors).toEqual({ home: 'rose', work: 'blue' });
    expect(normalized.remind_weekdays).toEqual(['mon', 'fri']);
    expect(normalized.remind_utc_offset_minutes).toBe(60);
    expect(normalized.remind_at).toBe('2026-12-18T08:30:00.000Z');
    expect(alignReminderWeekday('2026-12-16T08:30:00.000Z', ['mon', 'fri'], 60)).toBe(
      '2026-12-18T08:30:00.000Z',
    );
  });

  it('drops weekdays and offset when no reminder exists', () => {
    const normalized = normalizeItemWrite({
      body: 'note',
      remind_weekdays: ['mon'],
      remind_utc_offset_minutes: 60,
    });
    expect(normalized.remind_weekdays).toEqual([]);
    expect(normalized.remind_utc_offset_minutes).toBeNull();
  });

  it('drops recurrence when there is no date', () => {
    const normalized = normalizeItemWrite({ body: 'note', recurrence: 'daily' });
    expect(normalized.recurrence).toBe('none');
    expect(normalized.status).toBe('note');
  });

  it('round-trips datetime-local values', () => {
    const iso = '2026-12-20T10:30:00.000Z';
    const local = toLocalInput(iso);
    expect(local).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/);
    expect(fromLocalInput(local)).toBe(iso);
    expect(fromLocalInput('')).toBeNull();
  });

  it('truncates by Unicode code points without splitting surrogate pairs', () => {
    const exactBoundary = `${'a'.repeat(199)}😀`;
    expect(codePointLength(exactBoundary)).toBe(200);
    const normalized = normalizeItemWrite({ title: exactBoundary });
    expect(normalized.title).toBe(exactBoundary);
    expect(Array.from(normalized.title ?? '')).toHaveLength(200);
    expect(normalized.title).not.toMatch(/[\uD800-\uDFFF]/u);

    const overBoundary = `${'a'.repeat(199)}😀tail`;
    expect(truncateChars(overBoundary, 200)).toBe(exactBoundary);

    const labelBoundary = `${'a'.repeat(31)}😀tail`;
    const labels = parseLabels(`#${labelBoundary}`);
    expect(labels).toEqual([`${'a'.repeat(31)}😀`]);
    expect(labels[0]).toBe(wellFormedText(labels[0]));
  });

  it('replaces unpaired surrogates in text and persisted structures', () => {
    const malformed = `a\uD83D`;
    expect(wellFormedText(malformed)).toBe('a\uFFFD');
    expect(wellFormedText('a\uDE00b')).toBe('a\uFFFDb');
    expect(wellFormedText('ok 😀')).toBe('ok 😀');

    const normalized = normalizeItemWrite({
      title: malformed,
      body: `body\uD800`,
      checklist: [{ id: 'a', text: `check\uDC00`, done: false }],
    });
    expect(JSON.parse(JSON.stringify(normalized))).toEqual(normalized);

    const sanitized = sanitizeWellFormedDeep({
      nested: [{ text: `bad\uD800text` }],
      value: 3,
    });
    expect(sanitized).toEqual({ nested: [{ text: 'bad\uFFFDtext' }], value: 3 });
  });

  it('picks due/reminder anchors and rebuilds write payloads', () => {
    const now = new Date(2026, 11, 16, 9, 0, 0);
    const today = new Date(2026, 11, 16, 18, 5, 0).toISOString();
    const tomorrow = new Date(2026, 11, 17, 8, 0, 0).toISOString();
    const item: Item = {
      id: 'x',
      kind: 'item',
      status: 'todo',
      version: 1,
      created_at: today,
      updated_at: today,
      due_at: tomorrow,
      remind_at: today,
    };
    expect(itemNextDate(item)).toBe(today);
    expect(itemScheduleAnchor(item)).toBe(tomorrow);
    expect(itemScheduleAnchor({ ...item, due_at: null })).toBe(today);
    expect(writeFromItem(item)).toMatchObject({
      status: 'todo',
      due_at: tomorrow,
      remind_at: today,
      recurrence: 'none',
    });
    void now;
  });
});
