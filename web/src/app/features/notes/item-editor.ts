import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  OnDestroy,
  OnInit,
  computed,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';

import type {
  ChecklistEntry,
  ItemStatus,
  ItemWrite,
  LabelColor,
  Recurrence,
  ReminderWeekday,
} from '../../core/api.models';
import { ItemEditorService, type EditorState } from '../../core/editor.service';
import { I18nService, type MessageKey } from '../../core/i18n.service';
import {
  MAX_CHECKLIST_ENTRIES,
  MAX_LABELS,
  alignReminderWeekday,
  cleanSingleLine,
  fromLocalInput,
  itemWriteHasContent,
  localUtcOffsetMinutes,
  newId,
  nextLocalReminderForWeekdays,
  normalizeItemWrite,
  parseLabels,
  toLocalInput,
  truncateChars,
  writeFromItem,
} from '../../core/item-utils';
import { KernoteStore } from '../../core/kernote-store';
import { DateTimeFieldComponent } from '../../ui/date-time-field';
import { IconComponent } from '../../ui/icon';
import { LabelColorPickerComponent } from '../../ui/label-color-picker';
import { SelectFieldComponent } from '../../ui/select-field';
import { WeekdayPickerComponent } from '../../ui/weekday-picker';
import { OVERLAY_EXIT_MS, exitDelay } from '../../ui/motion';

/**
 * Global note editor rendered as a Material bottom sheet on mobile and a
 * 28px-radius dialog on larger screens. Edits the complete unified item and
 * delegates persistence to the optimistic store.
 */
@Component({
  selector: 'app-item-editor',
  imports: [
    IconComponent,
    DateTimeFieldComponent,
    LabelColorPickerComponent,
    SelectFieldComponent,
    WeekdayPickerComponent,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './item-editor.html',
})
export class ItemEditorComponent implements OnInit, OnDestroy {
  private readonly store = inject(KernoteStore);
  private readonly editor = inject(ItemEditorService);
  protected readonly i18n = inject(I18nService);
  private readonly dialogPanel = viewChild<ElementRef<HTMLElement>>('dialogPanel');

  readonly state = input.required<EditorState>();

  protected readonly maxLabels = MAX_LABELS;
  protected readonly statusOptions: Array<{ value: ItemStatus; labelKey: MessageKey }> = [
    { value: 'note', labelKey: 'status.note' },
    { value: 'todo', labelKey: 'status.todo' },
    { value: 'done', labelKey: 'status.done' },
  ];
  protected readonly recurrenceOptions: Array<{ value: Recurrence; labelKey: MessageKey }> = [
    { value: 'none', labelKey: 'recurrence.none' },
    { value: 'daily', labelKey: 'recurrence.daily' },
    { value: 'weekly', labelKey: 'recurrence.weekly' },
    { value: 'monthly', labelKey: 'recurrence.monthly' },
  ];

  protected readonly title = signal('');
  protected readonly body = signal('');
  protected readonly status = signal<ItemStatus>('note');
  protected readonly pinned = signal(false);
  protected readonly archived = signal(false);
  protected readonly labels = signal<string[]>([]);
  protected readonly labelColors = signal<Record<string, LabelColor | null>>({});
  protected readonly labelDraft = signal('');
  protected readonly checklist = signal<ChecklistEntry[]>([]);
  protected readonly newChecklistText = signal('');
  protected readonly dueLocal = signal('');
  protected readonly remindLocal = signal('');
  protected readonly remindWeekdays = signal<ReminderWeekday[]>([]);
  protected readonly recurrence = signal<Recurrence>('none');
  protected readonly error = signal<string | null>(null);
  protected readonly confirmDelete = signal(false);
  protected readonly closing = signal(false);

  protected readonly isEdit = computed(() => this.state().mode === 'edit');
  protected readonly hasAnyDate = computed(() => Boolean(this.dueLocal() || this.remindLocal()));
  protected readonly recurrenceSelectOptions = computed(() =>
    this.recurrenceOptions.map((option) => ({
      value: option.value,
      label: this.i18n.t(option.labelKey),
    })),
  );

  private readonly touchedLabelColors = new Set<string>();

  private previousBodyOverflow: string | null = null;
  private focusTimer: ReturnType<typeof setTimeout> | null = null;
  private closeTimer: ReturnType<typeof setTimeout> | null = null;

  ngOnInit(): void {
    const state = this.state();
    const write: ItemWrite =
      state.mode === 'edit' ? writeFromItem(state.item) : { ...(state.prefill ?? {}) };
    this.title.set(write.title ?? '');
    this.body.set(write.body ?? '');
    this.status.set(write.status ?? 'note');
    this.pinned.set(Boolean(write.pinned));
    this.archived.set(Boolean(write.archived));
    this.labels.set(parseLabels('', write.labels ?? []));
    this.labelColors.set({ ...(write.label_colors ?? {}) });
    this.checklist.set(
      (write.checklist ?? []).map((entry) => ({
        id: entry.id || newId(),
        text: entry.text,
        done: Boolean(entry.done),
      })),
    );
    this.dueLocal.set(toLocalInput(write.due_at ?? null));
    this.remindLocal.set(toLocalInput(write.remind_at ?? null));
    this.remindWeekdays.set([...(write.remind_weekdays ?? [])]);
    this.recurrence.set(write.recurrence ?? 'none');

    if (typeof document !== 'undefined') {
      this.previousBodyOverflow = document.body.style.overflow;
      document.body.style.overflow = 'hidden';
    }
  }

  ngAfterViewInit(): void {
    this.focusTimer = setTimeout(() => {
      const root = this.dialogPanel()?.nativeElement;
      root?.querySelector<HTMLElement>('[data-autofocus]')?.focus();
    }, 0);
  }

  ngOnDestroy(): void {
    if (this.focusTimer !== null) clearTimeout(this.focusTimer);
    if (this.closeTimer !== null) clearTimeout(this.closeTimer);
    if (typeof document !== 'undefined' && this.previousBodyOverflow !== null) {
      document.body.style.overflow = this.previousBodyOverflow;
    }
  }

  @HostListener('document:keydown.escape')
  protected onEscape(): void {
    this.close();
  }

  protected onBackdrop(event: MouseEvent): void {
    if (event.target === event.currentTarget) this.close();
  }

  protected close(): void {
    if (this.closing()) return;
    this.closing.set(true);
    const action = () => this.editor.close();
    const delay = exitDelay(OVERLAY_EXIT_MS);
    if (delay === 0) {
      action();
      return;
    }
    if (this.closeTimer !== null) clearTimeout(this.closeTimer);
    this.closeTimer = setTimeout(() => {
      this.closeTimer = null;
      action();
    }, delay);
  }

  protected onTitleInput(event: Event): void {
    this.title.set((event.target as HTMLInputElement).value);
  }

  protected onBodyInput(event: Event): void {
    this.body.set((event.target as HTMLTextAreaElement).value);
  }

  protected setStatus(value: ItemStatus): void {
    if (value === 'note' && this.hasAnyDate() && this.status() !== 'note') return;
    this.status.set(value);
  }

  protected onDueValue(value: string): void {
    this.onDateChanged(value, 'due');
  }

  protected onRemindValue(value: string): void {
    if (!value) {
      this.remindWeekdays.set([]);
      this.onDateChanged('', 'remind');
      return;
    }
    if (value) {
      const weekdays = this.remindWeekdays();
      const iso = fromLocalInput(value);
      if (iso && weekdays.length > 0) {
        const offset = localUtcOffsetMinutes(new Date(value));
        value = toLocalInput(alignReminderWeekday(iso, weekdays, offset));
      }
    }
    this.onDateChanged(value, 'remind');
  }

  protected onRemindWeekdaysChange(weekdays: ReminderWeekday[]): void {
    this.remindWeekdays.set(weekdays);
    if (weekdays.length > 0) {
      const current = this.remindLocal();
      if (!current) {
        this.remindLocal.set(nextLocalReminderForWeekdays(weekdays));
        if (this.status() === 'note') this.status.set('todo');
        return;
      }
      const iso = fromLocalInput(current);
      if (iso) {
        const offset = localUtcOffsetMinutes(new Date(current));
        this.remindLocal.set(toLocalInput(alignReminderWeekday(iso, weekdays, offset)));
      }
    }
  }

  private onDateChanged(value: string, field: 'due' | 'remind'): void {
    if (field === 'due') this.dueLocal.set(value);
    else this.remindLocal.set(value);
    if (value && this.status() === 'note') this.status.set('todo');
    if (!this.hasAnyDate()) this.recurrence.set('none');
  }

  protected clearDue(): void {
    this.dueLocal.set('');
    if (!this.hasAnyDate()) this.recurrence.set('none');
  }

  protected clearRemind(): void {
    this.remindLocal.set('');
    this.remindWeekdays.set([]);
    if (!this.hasAnyDate()) this.recurrence.set('none');
  }

  protected onRecurrenceValue(value: string): void {
    this.recurrence.set(value as Recurrence);
  }

  protected labelColor(label: string): LabelColor | null {
    const key = label.toLowerCase();
    const draft = this.labelColors();
    if (Object.prototype.hasOwnProperty.call(draft, key)) return draft[key] ?? null;
    return this.store.labelColors()[key] ?? null;
  }

  protected setLabelColor(label: string, color: LabelColor | null): void {
    const key = label.toLowerCase();
    this.touchedLabelColors.add(key);
    this.labelColors.update((colors) => ({ ...colors, [key]: color }));
  }

  protected onLabelDraftInput(event: Event): void {
    this.labelDraft.set((event.target as HTMLInputElement).value);
  }

  protected onLabelKeydown(event: KeyboardEvent): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      this.addLabelsFromDraft();
    }
  }

  protected addLabelsFromDraft(): void {
    const draft = this.labelDraft().trim();
    if (!draft) return;
    const next = parseLabels(draft, this.labels());
    if (next.length > MAX_LABELS) {
      this.error.set(this.i18n.t('itemEditor.errorLabelsMax', { max: MAX_LABELS }));
      return;
    }
    this.labels.set(next);
    this.labelDraft.set('');
    this.error.set(null);
  }

  protected removeLabel(label: string): void {
    this.labels.update((labels) => labels.filter((item) => item !== label));
    const key = label.toLowerCase();
    this.labelColors.update((colors) => {
      const next = { ...colors };
      delete next[key];
      return next;
    });
  }

  protected onNewChecklistInput(event: Event): void {
    this.newChecklistText.set((event.target as HTMLInputElement).value);
  }

  protected onNewChecklistKeydown(event: KeyboardEvent): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      this.addChecklistItem();
    }
  }

  protected addChecklistItem(): void {
    const text = truncateChars(cleanSingleLine(this.newChecklistText()), 500);
    if (!text) return;
    if (this.checklist().length >= MAX_CHECKLIST_ENTRIES) {
      this.error.set(this.i18n.t('itemEditor.errorChecklistMax', { max: MAX_CHECKLIST_ENTRIES }));
      return;
    }
    this.checklist.update((entries) => [...entries, { id: newId(), text, done: false }]);
    this.newChecklistText.set('');
    this.error.set(null);
  }

  protected toggleChecklistEntry(id: string): void {
    this.checklist.update((entries) =>
      entries.map((entry) => (entry.id === id ? { ...entry, done: !entry.done } : entry)),
    );
  }

  protected updateChecklistText(id: string, event: Event): void {
    const text = (event.target as HTMLInputElement).value;
    this.checklist.update((entries) =>
      entries.map((entry) => (entry.id === id ? { ...entry, text } : entry)),
    );
  }

  protected removeChecklistEntry(id: string): void {
    this.checklist.update((entries) => entries.filter((entry) => entry.id !== id));
  }

  protected onPinnedChange(event: Event): void {
    this.pinned.set((event.target as HTMLInputElement).checked);
  }

  protected onArchivedChange(event: Event): void {
    this.archived.set((event.target as HTMLInputElement).checked);
  }

  protected save(): void {
    let labels = [...this.labels()];
    const labelDraft = this.labelDraft().trim();
    if (labelDraft) {
      labels = parseLabels(labelDraft, labels);
      if (labels.length > MAX_LABELS) {
        this.error.set(this.i18n.t('itemEditor.errorLabelsMax', { max: MAX_LABELS }));
        return;
      }
    }

    let checklist = [...this.checklist()];
    const pendingChecklist = truncateChars(cleanSingleLine(this.newChecklistText()), 500);
    if (pendingChecklist) {
      if (checklist.length >= MAX_CHECKLIST_ENTRIES) {
        this.error.set(this.i18n.t('itemEditor.errorChecklistMax', { max: MAX_CHECKLIST_ENTRIES }));
        return;
      }
      checklist = [...checklist, { id: newId(), text: pendingChecklist, done: false }];
    }
    checklist = checklist
      .map((entry) => ({ ...entry, text: truncateChars(cleanSingleLine(entry.text), 500) }))
      .filter((entry) => entry.text.length > 0);

    const labelColors: Record<string, LabelColor> = {};
    for (const label of labels) {
      const color = this.labelColor(label);
      if (color) labelColors[label.toLowerCase()] = color;
    }
    const remindAt = fromLocalInput(this.remindLocal());
    const weekdays = remindAt ? this.remindWeekdays() : [];
    const remindOffset =
      remindAt && weekdays.length > 0 && this.remindLocal()
        ? localUtcOffsetMinutes(new Date(this.remindLocal()))
        : null;

    const write: ItemWrite = {
      title: this.title().trim() || null,
      body: this.body(),
      status: this.status(),
      pinned: this.pinned(),
      archived: this.archived(),
      labels,
      label_colors: labelColors,
      checklist,
      due_at: fromLocalInput(this.dueLocal()),
      remind_at: remindAt,
      remind_weekdays: weekdays,
      remind_utc_offset_minutes: remindOffset,
      recurrence: this.recurrence(),
    };

    const normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) {
      this.error.set(this.i18n.t('itemEditor.errorContent'));
      return;
    }

    const state = this.state();
    if (state.mode === 'edit') {
      const updated = this.store.replaceItem(state.item.id, write);
      if (!updated) {
        this.error.set(this.i18n.t('itemEditor.errorUnavailable'));
        return;
      }
    } else {
      this.store.createItem(write);
    }
    for (const key of this.touchedLabelColors) {
      const label = labels.find((item) => item.toLowerCase() === key);
      if (!label) continue;
      const draft = this.labelColors();
      const color = Object.prototype.hasOwnProperty.call(draft, key)
        ? draft[key]
        : (this.store.labelColors()[key] ?? null);
      this.store.applyLabelColor(label, color);
    }
    this.close();
  }

  protected deleteItem(): void {
    const state = this.state();
    if (state.mode === 'edit') {
      this.store.deleteItem(state.item.id);
    }
    this.close();
  }
}
