import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { DocumentSummary, DocumentsService } from '../documents/documents.service';
import { InvoiceRow, InvoiceStatus, InvoicesService, UnbilledNote } from './invoices.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** Today in the browser's time zone, as `YYYY-MM-DD`. */
function today(): string {
  const now = new Date();
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/**
 * One invoice for several delivery notes of the same customer, and the list of
 * invoices with their status (PED-02). It needs `billing.issue`; the API
 * checks it again.
 */
@Component({
  selector: 'app-invoices',
  imports: [StackedTable],
  templateUrl: './invoices.html',
  styleUrl: './invoices.css',
})
export class Invoices {
  protected readonly aria = {
    pick: (number: string) => $localize`Pick ${number}`,
  };

  private readonly invoices = inject(InvoicesService);
  private readonly documents = inject(DocumentsService);

  protected readonly customerId = signal('');
  protected readonly notes = signal<UnbilledNote[] | null>(null);
  protected readonly selected = signal<ReadonlySet<number>>(new Set());
  protected readonly date = signal(today());
  protected readonly dueDate = signal('');
  protected readonly installments = signal('1');
  protected readonly text = signal('');

  protected readonly filter = signal<InvoiceStatus | ''>('');
  protected readonly rows = signal<InvoiceRow[]>([]);
  protected readonly statuses: readonly InvoiceStatus[] = ['pending', 'paid', 'overdue', 'voided'];

  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly issued = signal<DocumentSummary | null>(null);

  /** Total with VAT of the picked delivery notes, in cents. */
  protected readonly total = computed(() =>
    (this.notes() ?? [])
      .filter((note) => this.selected().has(note.id))
      .reduce((sum, note) => sum + note.total_cents, 0),
  );

  constructor() {
    void this.reload();
  }

  protected money(cents: number): string {
    return (cents / 100).toLocaleString('en-GB', { style: 'currency', currency: 'EUR' });
  }

  protected async search(): Promise<void> {
    const id = Number(this.customerId());
    if (!Number.isInteger(id) || id < 1) {
      this.error.set($localize`Type the customer ID.`);
      return;
    }
    await this.run(async () => {
      this.notes.set(await this.invoices.unbilled(id));
      this.selected.set(new Set());
      this.issued.set(null);
    });
  }

  protected toggle(note: UnbilledNote): void {
    const next = new Set(this.selected());
    if (!next.delete(note.id)) next.add(note.id);
    this.selected.set(next);
  }

  protected async issue(): Promise<void> {
    const ids = [...this.selected()];
    if (ids.length === 0) {
      this.error.set($localize`Pick at least one delivery note.`);
      return;
    }
    await this.run(async () => {
      const done = await this.invoices.issue({
        date: this.date(),
        due_date: this.dueDate() || undefined,
        customer_id: Number(this.customerId()),
        delivery_note_ids: ids,
        installments: Number(this.installments()),
        notes: this.text().trim() || undefined,
      });
      this.issued.set(done);
      this.notes.set(await this.invoices.unbilled(Number(this.customerId())));
      this.selected.set(new Set());
      this.rows.set(await this.invoices.list(this.filter() || undefined));
    });
  }

  protected async setFilter(value: string): Promise<void> {
    this.filter.set(value as InvoiceStatus | '');
    await this.run(() => this.reload());
  }

  protected async download(document: DocumentSummary): Promise<void> {
    await this.run(async () => {
      const blob = await this.documents.download(document.id);
      const link = window.document.createElement('a');
      link.href = URL.createObjectURL(blob);
      link.download = document.name;
      link.click();
      URL.revokeObjectURL(link.href);
    });
  }

  private async reload(): Promise<void> {
    this.rows.set(await this.invoices.list(this.filter() || undefined));
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    try {
      await action();
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not complete the request.`));
    } finally {
      this.busy.set(false);
    }
  }
}
