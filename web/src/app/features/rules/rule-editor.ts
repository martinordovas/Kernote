import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  OnDestroy,
  OnInit,
  computed,
  inject,
  input,
  output,
  signal,
  viewChild,
  type WritableSignal,
} from '@angular/core';

import type {
  ItemStatus,
  Rule,
  RuleAction,
  RuleActionType,
  RuleCondition,
  RuleConfig,
  RuleTrigger,
  RuleTriggerType,
  RuleWrite,
} from '../../core/api.models';
import { I18nService, type MessageKey } from '../../core/i18n.service';
import {
  MAX_LABELS,
  actionRequiresSource,
  cleanBody,
  cleanLabel,
  cleanSingleLine,
  codePointLength,
  parseLabels,
  wellFormedText,
} from '../../core/item-utils';
import { KernoteStore } from '../../core/kernote-store';
import { IconComponent } from '../../ui/icon';
import { SelectFieldComponent, type SelectOption } from '../../ui/select-field';
import { OVERLAY_EXIT_MS, exitDelay } from '../../ui/motion';

const MAX_DELAY_MINUTES = 5 * 365 * 24 * 60;
const MAX_SCHEDULE_MINUTES = 30 * 24 * 60;

type TriggerSelect = '' | 'true' | 'false';
type StatusSelect = '' | ItemStatus;

interface Option<T extends string> {
  value: T;
  labelKey: MessageKey;
}

/** Create/edit dialog for declarative `trigger -> condition -> action` rules. */
@Component({
  selector: 'app-rule-editor',
  imports: [IconComponent, SelectFieldComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './rule-editor.html',
})
export class RuleEditorComponent implements OnInit, AfterViewInit, OnDestroy {
  private readonly store = inject(KernoteStore);
  protected readonly i18n = inject(I18nService);
  private readonly dialogPanel = viewChild<ElementRef<HTMLElement>>('dialogPanel');

  readonly rule = input<Rule | null>(null);
  readonly closed = output<void>();

  protected readonly maxDelayMinutes = MAX_DELAY_MINUTES;
  protected readonly maxScheduleMinutes = MAX_SCHEDULE_MINUTES;

  protected readonly triggerOptions: Array<Option<RuleTriggerType>> = [
    { value: 'item_completed', labelKey: 'ruleEditor.trigger.completed' },
    { value: 'item_due', labelKey: 'ruleEditor.trigger.due' },
    { value: 'label_added', labelKey: 'ruleEditor.trigger.labelAdded' },
    { value: 'schedule', labelKey: 'ruleEditor.trigger.schedule' },
  ];

  private readonly allActionOptions: Array<Option<RuleActionType>> = [
    { value: 'reschedule', labelKey: 'ruleEditor.action.reschedule' },
    { value: 'clone_item', labelKey: 'ruleEditor.action.clone' },
    { value: 'create_item', labelKey: 'ruleEditor.action.create' },
    { value: 'add_label', labelKey: 'ruleEditor.action.addLabel' },
    { value: 'remove_label', labelKey: 'ruleEditor.action.removeLabel' },
    { value: 'pin', labelKey: 'ruleEditor.action.pin' },
    { value: 'notify', labelKey: 'ruleEditor.action.notify' },
  ];

  protected readonly name = signal('');
  protected readonly enabled = signal(true);
  protected readonly triggerType = signal<RuleTriggerType>('item_completed');
  protected readonly triggerLabel = signal('');
  protected readonly everyMinutes = signal('15');

  protected readonly condStatus = signal<StatusSelect>('');
  protected readonly condPinned = signal<TriggerSelect>('');
  protected readonly condHasDue = signal<TriggerSelect>('');
  protected readonly condHasReminder = signal<TriggerSelect>('');
  protected readonly condLabel = signal('');
  protected readonly condTitle = signal('');

  protected readonly actionType = signal<RuleActionType>('pin');
  protected readonly dueMinutes = signal('');
  protected readonly remindMinutes = signal('');
  protected readonly cloneTitle = signal('');
  protected readonly createTitle = signal('');
  protected readonly createBody = signal('');
  protected readonly createLabelsText = signal('');
  protected readonly createPinned = signal(false);
  protected readonly createStatus = signal<StatusSelect>('');
  protected readonly labelName = signal('');
  protected readonly notifyMessage = signal('');
  protected readonly error = signal<string | null>(null);
  protected readonly closing = signal(false);

  protected readonly actionOptions = computed<Array<Option<RuleActionType>>>(() => {
    if (this.triggerType() !== 'schedule') return this.allActionOptions;
    return this.allActionOptions.filter((option) => !actionRequiresSource(option.value));
  });

  protected readonly triggerSelectOptions = computed<SelectOption[]>(() =>
    this.triggerOptions.map((option) => ({
      value: option.value,
      label: this.i18n.t(option.labelKey),
    })),
  );
  protected readonly statusSelectOptions = computed<SelectOption[]>(() => [
    { value: '', label: this.i18n.t('ruleEditor.any') },
    { value: 'note', label: this.i18n.t('status.note') },
    { value: 'todo', label: this.i18n.t('status.todo') },
    { value: 'done', label: this.i18n.t('status.done') },
  ]);
  protected readonly yesNoSelectOptions = computed<SelectOption[]>(() => [
    { value: '', label: this.i18n.t('ruleEditor.any') },
    { value: 'true', label: this.i18n.t('ruleEditor.yes') },
    { value: 'false', label: this.i18n.t('ruleEditor.no') },
  ]);
  protected readonly actionSelectOptions = computed<SelectOption[]>(() =>
    this.actionOptions().map((option) => ({
      value: option.value,
      label: this.i18n.t(option.labelKey),
    })),
  );
  protected readonly createStatusSelectOptions = computed<SelectOption[]>(() => [
    { value: '', label: this.i18n.t('ruleEditor.statusAuto') },
    { value: 'note', label: this.i18n.t('status.note') },
    { value: 'todo', label: this.i18n.t('status.todo') },
    { value: 'done', label: this.i18n.t('status.done') },
  ]);

  private previousBodyOverflow: string | null = null;
  private focusTimer: ReturnType<typeof setTimeout> | null = null;
  private closeTimer: ReturnType<typeof setTimeout> | null = null;

  ngOnInit(): void {
    const rule = this.rule();
    if (!rule) return;
    this.name.set(rule.name);
    this.enabled.set(rule.enabled);

    const trigger = rule.config.trigger;
    this.triggerType.set(trigger.type);
    if (trigger.type === 'label_added') this.triggerLabel.set(trigger.label);
    if (trigger.type === 'schedule') this.everyMinutes.set(String(trigger.every_minutes));

    const condition = rule.config.condition ?? {};
    if (condition.status) this.condStatus.set(condition.status);
    if (condition.pinned != null) this.condPinned.set(condition.pinned ? 'true' : 'false');
    if (condition.has_due != null) this.condHasDue.set(condition.has_due ? 'true' : 'false');
    if (condition.has_reminder != null) {
      this.condHasReminder.set(condition.has_reminder ? 'true' : 'false');
    }
    if (condition.label) this.condLabel.set(condition.label);
    if (condition.title_contains) this.condTitle.set(condition.title_contains);

    const action = rule.config.action;
    this.actionType.set(action.type);
    switch (action.type) {
      case 'reschedule':
        if (action.due_in_minutes != null) this.dueMinutes.set(String(action.due_in_minutes));
        if (action.remind_in_minutes != null) {
          this.remindMinutes.set(String(action.remind_in_minutes));
        }
        break;
      case 'clone_item':
        if (action.title) this.cloneTitle.set(action.title);
        if (action.due_in_minutes != null) this.dueMinutes.set(String(action.due_in_minutes));
        if (action.remind_in_minutes != null) {
          this.remindMinutes.set(String(action.remind_in_minutes));
        }
        break;
      case 'create_item':
        this.createTitle.set(action.title);
        if (action.body) this.createBody.set(action.body);
        if (action.labels?.length) this.createLabelsText.set(action.labels.join(', '));
        this.createPinned.set(Boolean(action.pinned));
        if (action.status) this.createStatus.set(action.status);
        if (action.due_in_minutes != null) this.dueMinutes.set(String(action.due_in_minutes));
        if (action.remind_in_minutes != null) {
          this.remindMinutes.set(String(action.remind_in_minutes));
        }
        break;
      case 'add_label':
      case 'remove_label':
        this.labelName.set(action.label);
        break;
      case 'notify':
        if (action.message) this.notifyMessage.set(action.message);
        break;
      case 'pin':
        break;
    }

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
    const action = () => this.closed.emit();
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

  protected setText(target: WritableSignal<string>, event: Event): void {
    target.set((event.target as HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement).value);
    if (this.error()) this.error.set(null);
  }

  protected setChecked(target: WritableSignal<boolean>, event: Event): void {
    target.set((event.target as HTMLInputElement).checked);
  }

  protected setCondStatus(value: string): void {
    this.condStatus.set(value as StatusSelect);
  }

  protected setTriggerSelect(target: WritableSignal<TriggerSelect>, value: string): void {
    target.set(value as TriggerSelect);
  }

  protected setCreateStatus(value: string): void {
    this.createStatus.set(value as StatusSelect);
  }

  protected onTriggerChange(value: string): void {
    const trigger = value as RuleTriggerType;
    this.triggerType.set(trigger);
    if (trigger === 'schedule' && actionRequiresSource(this.actionType())) {
      this.actionType.set('create_item');
    }
    this.error.set(null);
  }

  protected onActionChange(value: string): void {
    this.actionType.set(value as RuleActionType);
    this.error.set(null);
  }

  protected save(): void {
    try {
      const write = this.buildWrite();
      const existing = this.rule();
      const saved = existing
        ? this.store.updateRule(existing.id, write)
        : this.store.createRule(write);
      if (!saved) {
        throw new Error(this.i18n.t('ruleEditor.errorSave'));
      }
      this.close();
    } catch (error) {
      this.error.set(error instanceof Error ? error.message : this.i18n.t('ruleEditor.errorSave'));
    }
  }

  private buildWrite(): RuleWrite {
    const name = wellFormedText(cleanSingleLine(this.name()));
    if (!name) throw new Error(this.i18n.t('ruleEditor.errorNameRequired'));
    if (codePointLength(name) > 120) throw new Error(this.i18n.t('ruleEditor.errorNameMax'));

    const trigger = this.buildTrigger();
    const condition = trigger.type === 'schedule' ? {} : this.buildCondition();
    const action = this.buildAction(trigger.type);

    return {
      name,
      enabled: this.enabled(),
      config: { trigger, condition, action } satisfies RuleConfig,
    };
  }

  private buildTrigger(): RuleTrigger {
    switch (this.triggerType()) {
      case 'item_completed':
        return { type: 'item_completed' };
      case 'item_due':
        return { type: 'item_due' };
      case 'label_added': {
        const label = cleanLabel(this.triggerLabel());
        if (!label) throw new Error(this.i18n.t('ruleEditor.errorTriggerLabel'));
        return { type: 'label_added', label };
      }
      case 'schedule': {
        const minutes = this.parseScheduleMinutes(this.everyMinutes());
        return { type: 'schedule', every_minutes: minutes };
      }
    }
  }

  private buildCondition(): RuleCondition {
    const condition: RuleCondition = {};
    const status = this.condStatus();
    if (status !== '') condition.status = status;
    const pinned = this.condPinned();
    if (pinned !== '') condition.pinned = pinned === 'true';
    const hasDue = this.condHasDue();
    if (hasDue !== '') condition.has_due = hasDue === 'true';
    const hasReminder = this.condHasReminder();
    if (hasReminder !== '') condition.has_reminder = hasReminder === 'true';
    const label = cleanLabel(this.condLabel());
    if (label) condition.label = label;
    const text = wellFormedText(cleanSingleLine(this.condTitle()));
    if (text) condition.title_contains = text;
    return condition;
  }

  private buildAction(trigger: RuleTriggerType): RuleAction {
    switch (this.actionType()) {
      case 'reschedule': {
        const due = this.parseOptionalDelay(this.dueMinutes(), 'ruleEditor.fieldDueDelay');
        const remind = this.parseOptionalDelay(
          this.remindMinutes(),
          'ruleEditor.fieldReminderDelay',
        );
        if (due === null && remind === null) {
          throw new Error(this.i18n.t('ruleEditor.errorRescheduleDelay'));
        }
        return { type: 'reschedule', due_in_minutes: due, remind_in_minutes: remind };
      }
      case 'clone_item': {
        const title = wellFormedText(cleanSingleLine(this.cloneTitle()));
        if (codePointLength(title) > 200) {
          throw new Error(this.i18n.t('ruleEditor.errorCloneTitleMax'));
        }
        return {
          type: 'clone_item',
          title: title || null,
          due_in_minutes: this.parseOptionalDelay(this.dueMinutes(), 'ruleEditor.fieldDueDelay'),
          remind_in_minutes: this.parseOptionalDelay(
            this.remindMinutes(),
            'ruleEditor.fieldReminderDelay',
          ),
        };
      }
      case 'create_item': {
        const title = wellFormedText(cleanSingleLine(this.createTitle()));
        if (!title) throw new Error(this.i18n.t('ruleEditor.errorCreateTitle'));
        if (codePointLength(title) > 200) {
          throw new Error(this.i18n.t('ruleEditor.errorCreateTitleMax'));
        }
        const body = wellFormedText(cleanBody(this.createBody()));
        if (codePointLength(body) > 20_000) {
          throw new Error(this.i18n.t('ruleEditor.errorCreateBodyMax'));
        }
        const labels = parseLabels(this.createLabelsText());
        if (labels.length > MAX_LABELS) {
          throw new Error(this.i18n.t('ruleEditor.errorCreateLabelsMax', { max: MAX_LABELS }));
        }
        const status = this.createStatus();
        return {
          type: 'create_item',
          title,
          body: body || null,
          labels: labels.length > 0 ? labels : null,
          pinned: this.createPinned(),
          status: status === '' ? null : status,
          due_in_minutes: this.parseOptionalDelay(this.dueMinutes(), 'ruleEditor.fieldDueDelay'),
          remind_in_minutes: this.parseOptionalDelay(
            this.remindMinutes(),
            'ruleEditor.fieldReminderDelay',
          ),
        };
      }
      case 'add_label':
      case 'remove_label': {
        if (trigger === 'schedule') {
          throw new Error(this.i18n.t('ruleEditor.errorScheduleAction'));
        }
        const label = cleanLabel(this.labelName());
        if (!label) throw new Error(this.i18n.t('ruleEditor.errorActionLabel'));
        return { type: this.actionType() as 'add_label' | 'remove_label', label };
      }
      case 'pin':
        if (trigger === 'schedule') {
          throw new Error(this.i18n.t('ruleEditor.errorScheduleAction'));
        }
        return { type: 'pin' };
      case 'notify': {
        const message = wellFormedText(this.notifyMessage()).trim();
        if (codePointLength(message) > 500) {
          throw new Error(this.i18n.t('ruleEditor.errorNotifyMax'));
        }
        return { type: 'notify', message: message || null };
      }
    }
  }

  private parseScheduleMinutes(raw: string): number {
    const field = this.i18n.t('ruleEditor.fieldSchedule');
    const value = this.parseWholeNumber(raw, field);
    if (value < 1 || value > MAX_SCHEDULE_MINUTES) {
      throw new Error(this.i18n.t('ruleEditor.errorScheduleRange', { max: MAX_SCHEDULE_MINUTES }));
    }
    return value;
  }

  private parseOptionalDelay(raw: string, fieldKey: MessageKey): number | null {
    if (!raw.trim()) return null;
    const field = this.i18n.t(fieldKey);
    const value = this.parseWholeNumber(raw, field);
    if (value < 1 || value > MAX_DELAY_MINUTES) {
      throw new Error(this.i18n.t('ruleEditor.errorDelayRange', { field, max: MAX_DELAY_MINUTES }));
    }
    return value;
  }

  private parseWholeNumber(raw: string, field: string): number {
    const value = Number(raw.trim());
    if (!raw.trim() || !Number.isInteger(value)) {
      throw new Error(this.i18n.t('ruleEditor.errorWholeNumber', { field }));
    }
    return value;
  }
}
