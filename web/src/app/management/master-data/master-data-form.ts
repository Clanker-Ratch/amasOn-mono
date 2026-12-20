import { Component, OnInit, computed, inject, input, output, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import {
  Field,
  FormValues,
  MasterDataKind,
  emptyValues,
  isShown,
  recordValues,
  toBody,
} from './kinds';
import { MasterDataService, MasterRecord } from './master-data.service';

/**
 * The create and edit form of one kind of master data (WEB-05). It saves
 * through the API, which validates every field again.
 */
@Component({
  selector: 'app-master-data-form',
  templateUrl: './master-data-form.html',
  styleUrl: './master-data-form.css',
})
export class MasterDataForm implements OnInit {
  private readonly service = inject(MasterDataService);

  readonly kind = input.required<MasterDataKind>();
  /** The record to edit; null for a new one. */
  readonly record = input<MasterRecord | null>(null);
  /** The record as saved, with a message for the page. */
  readonly saved = output<string>();
  readonly cancelled = output<void>();

  protected readonly values = signal<FormValues>({});
  protected readonly saving = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly shownFields = computed(() =>
    this.kind().fields.filter((field) => isShown(field, this.values())),
  );

  ngOnInit(): void {
    const record = this.record();
    this.values.set(record ? recordValues(this.kind(), record) : emptyValues(this.kind()));
  }

  protected setValue(field: Field, value: string): void {
    this.values.update((values) => ({ ...values, [field.key]: value }));
  }

  protected async save(): Promise<void> {
    if (this.saving()) return;
    const kind = this.kind();
    const record = this.record();
    const body = toBody(kind, this.values());
    this.saving.set(true);
    this.error.set(null);
    try {
      if (record) {
        await this.service.update(kind.resource, record.id, body);
        this.saved.emit($localize`The ${kind.singular} was saved.`);
      } else {
        await this.service.create(kind.resource, { ...kind.createDefaults, ...body });
        this.saved.emit($localize`The ${kind.singular} was created.`);
      }
    } catch (error) {
      this.error.set(
        errorMessage(error, $localize`Could not save the ${kind.singular}. Try again.`),
      );
    } finally {
      this.saving.set(false);
    }
  }
}
