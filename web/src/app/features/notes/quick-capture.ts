import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';

import type { ChecklistEntry, ItemWrite, LabelColor, ReminderWeekday } from '../../core/api.models';
import { I18nService } from '../../core/i18n.service';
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
} from '../../core/item-utils';
import { KernoteStore } from '../../core/kernote-store';
import { DateTimeFieldComponent } from '../../ui/date-time-field';
import { IconComponent } from '../../ui/icon';
import { LabelColorPickerComponent } from '../../ui/label-color-picker';
import { WeekdayPickerComponent } from '../../ui/weekday-picker';

/**
 * One-tap capture in Keep style: type and press Save (or Ctrl/Cmd+Enter).
 * Task, Reminder, Checklist, and Labels are compact Material chips that expand
 * inline panels only when needed. On narrow screens the chips form a 2x2 grid
 * above a full-width Save button; from `sm` up they share one row with Save.
 */
@Component({
  selector: 'app-quick-capture',
  imports: [
    IconComponent,
    DateTimeFieldComponent,
    LabelColorPickerComponent,
    WeekdayPickerComponent,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: 'block' },
  templateUrl: './quick-capture.html',
})
export class QuickCaptureComponent {
  private readonly store = inject(KernoteStore);
  protected readonly i18n = inject(I18nService);
  private readonly bodyInput = viewChild<ElementRef<HTMLTextAreaElement>>('bodyInput');

  protected readonly maxLabels = MAX_LABELS;

  protected readonly body = signal('');
  protected readonly task = signal(false);
  protected readonly showReminder = signal(false);
  protected readonly remindLocal = signal('');
  protected readonly remindWeekdays = signal<ReminderWeekday[]>([]);
  protected readonly showChecklist = signal(false);
  protected readonly checklist = signal<ChecklistEntry[]>([]);
  protected readonly newChecklistText = signal('');
  protected readonly showLabels = signal(false);
  protected readonly labelsText = signal('');
  protected readonly labelColors = signal<Record<string, LabelColor | null>>({});
  protected readonly error = signal<string | null>(null);

  private readonly touchedLabelColors = new Set<string>();

  protected readonly previewLabels = computed(() => parseLabels(this.labelsText()));

  protected readonly canSave = computed(() => {
    if (this.body().trim().length > 0) return true;
    if (this.checklist().length > 0) return true;
    return this.showChecklist() && this.newChecklistText().trim().length > 0;
  });

  protected onBodyInput(event: Event): void {
    this.body.set((event.target as HTMLTextAreaElement).value);
    if (this.error()) this.error.set(null);
  }

  protected onBodyKeydown(event: KeyboardEvent): void {
    if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
      event.preventDefault();
      this.save();
    }
  }

  protected toggleTask(): void {
    this.task.update((value) => !value);
  }

  protected toggleReminder(): void {
    if (this.showReminder()) {
      this.showReminder.set(false);
      this.remindLocal.set('');
      this.remindWeekdays.set([]);
    } else {
      this.showReminder.set(true);
    }
  }

  protected onReminderValue(value: string): void {
    if (!value) {
      this.remindLocal.set('');
      this.remindWeekdays.set([]);
      return;
    }
    let next = value;
    const weekdays = this.remindWeekdays();
    const iso = fromLocalInput(value);
    if (iso && weekdays.length > 0) {
      const offset = localUtcOffsetMinutes(new Date(value));
      next = toLocalInput(alignReminderWeekday(iso, weekdays, offset));
    }
    this.remindLocal.set(next);
    if (this.error()) this.error.set(null);
  }

  protected onReminderWeekdaysChange(weekdays: ReminderWeekday[]): void {
    this.remindWeekdays.set(weekdays);
    if (weekdays.length === 0) return;
    const current = this.remindLocal();
    if (!current) {
      this.remindLocal.set(nextLocalReminderForWeekdays(weekdays));
      return;
    }
    const iso = fromLocalInput(current);
    if (!iso) return;
    const offset = localUtcOffsetMinutes(new Date(current));
    this.remindLocal.set(toLocalInput(alignReminderWeekday(iso, weekdays, offset)));
  }

  protected clearReminder(): void {
    this.showReminder.set(false);
    this.remindLocal.set('');
    this.remindWeekdays.set([]);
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

  protected toggleChecklist(): void {
    this.showChecklist.update((value) => !value);
  }

  protected onChecklistDraftInput(event: Event): void {
    this.newChecklistText.set((event.target as HTMLInputElement).value);
    if (this.error()) this.error.set(null);
  }

  protected onChecklistKeydown(event: KeyboardEvent): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      this.addChecklistItem();
    }
  }

  protected addChecklistItem(): void {
    const text = truncateChars(cleanSingleLine(this.newChecklistText()), 500);
    if (!text) return;
    if (this.checklist().length >= MAX_CHECKLIST_ENTRIES) {
      this.error.set(this.i18n.t('capture.errorChecklistMax', { max: MAX_CHECKLIST_ENTRIES }));
      return;
    }
    this.checklist.update((entries) => [...entries, { id: newId(), text, done: false }]);
    this.newChecklistText.set('');
    this.error.set(null);
  }

  protected removeChecklist(id: string): void {
    this.checklist.update((entries) => entries.filter((entry) => entry.id !== id));
  }

  protected toggleLabels(): void {
    if (this.showLabels()) {
      this.showLabels.set(false);
      this.labelsText.set('');
    } else {
      this.showLabels.set(true);
    }
  }

  protected onLabelsInput(event: Event): void {
    this.labelsText.set((event.target as HTMLInputElement).value);
  }

  protected save(): void {
    const checklistDraft = [...this.checklist()];
    if (this.showChecklist()) {
      const pending = truncateChars(cleanSingleLine(this.newChecklistText()), 500);
      if (pending) {
        if (checklistDraft.length >= MAX_CHECKLIST_ENTRIES) {
          this.error.set(this.i18n.t('capture.errorChecklistMax', { max: MAX_CHECKLIST_ENTRIES }));
          return;
        }
        checklistDraft.push({ id: newId(), text: pending, done: false });
      }
    }

    const labels = parseLabels(this.showLabels() ? this.labelsText() : '');
    if (labels.length > MAX_LABELS) {
      this.error.set(this.i18n.t('capture.errorLabelsMax', { max: MAX_LABELS }));
      return;
    }
    const labelColors: Record<string, LabelColor> = {};
    for (const label of labels) {
      const color = this.labelColor(label);
      if (color) labelColors[label.toLowerCase()] = color;
    }
    const remindLocal = this.showReminder() ? this.remindLocal() : '';
    const remindAt = fromLocalInput(remindLocal);
    const weekdays = remindAt ? this.remindWeekdays() : [];
    const remindOffset =
      remindAt && weekdays.length > 0 && remindLocal
        ? localUtcOffsetMinutes(new Date(remindLocal))
        : null;

    const write: ItemWrite = {
      title: null,
      body: this.body().trim() || null,
      status: this.task() ? 'todo' : 'note',
      pinned: false,
      archived: false,
      labels,
      label_colors: labelColors,
      checklist: checklistDraft,
      due_at: null,
      remind_at: remindAt,
      remind_weekdays: weekdays,
      remind_utc_offset_minutes: remindOffset,
      recurrence: 'none',
    };

    const normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) {
      this.error.set(this.i18n.t('capture.errorContent'));
      return;
    }
    const id = this.store.createItem(write);
    if (!id) {
      this.error.set(this.i18n.t('capture.errorSave'));
      return;
    }
    for (const key of this.touchedLabelColors) {
      const label = labels.find((item) => item.toLowerCase() === key);
      if (label) {
        const key2 = label.toLowerCase();
        const draft = this.labelColors();
        const color = Object.prototype.hasOwnProperty.call(draft, key2)
          ? draft[key2]
          : (this.store.labelColors()[key2] ?? null);
        this.store.applyLabelColor(label, color);
      }
    }
    this.reset();
  }

  private reset(): void {
    this.body.set('');
    this.task.set(false);
    this.showReminder.set(false);
    this.remindLocal.set('');
    this.remindWeekdays.set([]);
    this.showChecklist.set(false);
    this.checklist.set([]);
    this.newChecklistText.set('');
    this.showLabels.set(false);
    this.labelsText.set('');
    this.labelColors.set({});
    this.touchedLabelColors.clear();
    this.error.set(null);
    this.bodyInput()?.nativeElement.focus();
  }
}
