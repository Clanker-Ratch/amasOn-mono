import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { DocumentSummary, DocumentsService } from '../documents/documents.service';
import {
  BillableOrder,
  BillingForm,
  BillingKind,
  BillingService,
  IssuedDocuments,
} from './billing.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** One row of the lines table as typed, before it is checked. */
interface LineInput {
  readonly id: number;
  description: string;
  quantity: string;
  /** In euros, with a dot or a comma. */
  price: string;
}

const MAX_LINES = 25;

/** Today in the browser's time zone, as `YYYY-MM-DD`. */
function today(): string {
  const now = new Date();
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/** "12,50" or "12.5" → 1250; null when it is not an amount. */
export function toCents(value: string): number | null {
  const text = value.trim().replace(',', '.');
  if (!/^\d+(\.\d{1,2})?$/.test(text)) return null;
  return Math.round(Number(text) * 100);
}

/**
 * Delivery notes and invoices filled in by hand. The API prepares both files and
 * keeps them in Documents; the page then downloads the PDF. It needs
 * `billing.issue` (the administration department) or the administrator;
 * the API checks it again.
 */
@Component({
  selector: 'app-billing',
  imports: [StackedTable],
  templateUrl: './billing.html',
  styleUrl: './billing.css',
})
export class Billing {
  protected readonly aria = {
    description: (line: number) => $localize`Description of line ${line}`,
    quantity: (line: number) => $localize`Quantity of line ${line}`,
    price: (line: number) => $localize`Unit price of line ${line}`,
    remove: (line: number) => $localize`Remove line ${line}`,
  };

  private readonly billing = inject(BillingService);
  private readonly documents = inject(DocumentsService);
  private nextLine = 1;

  protected readonly kind = signal<BillingKind>('invoice');
  protected readonly number = signal('');
  protected readonly date = signal(today());
  protected readonly dueDate = signal('');
  protected readonly customerName = signal('');
  protected readonly taxId = signal('');
  protected readonly address = signal('');
  protected readonly deliveryAddress = signal('');
  protected readonly taxRate = signal('21');
  protected readonly notes = signal('');
  protected readonly lines = signal<LineInput[]>([this.emptyLine()]);

  /** The orders the delivery note can name; null until the tax ID is looked up. */
  protected readonly orders = signal<BillableOrder[] | null>(null);
  protected readonly ordersFailed = signal(false);
  protected readonly orderId = signal('');
  /** Counts lookups, so the answer to an older one never replaces a newer one. */
  private lookups = 0;

  protected readonly sending = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly issued = signal<IssuedDocuments | null>(null);
  protected readonly maxLines = MAX_LINES;

  protected readonly isInvoice = computed(() => this.kind() === 'invoice');

  /** Base, VAT and total in cents while typing; null if a price is wrong. */
  protected readonly totals = computed(() => {
    let base = 0;
    for (const line of this.lines()) {
      const cents = toCents(line.price);
      const quantity = Number(line.quantity);
      if (cents === null || !Number.isInteger(quantity)) return null;
      base += cents * quantity;
    }
    const rate = Number(this.taxRate());
    if (!Number.isInteger(rate)) return null;
    const tax = Math.floor((base * rate + 50) / 100);
    return { base, tax, total: base + tax };
  });

  protected setKind(kind: BillingKind): void {
    this.kind.set(kind);
    void this.lookUpOrders();
    this.issued.set(null);
    this.error.set(null);
  }

  protected setTaxId(value: string): void {
    this.taxId.set(value);
    this.forgetOrders();
  }

  /** Once the tax ID is written, offers the orders of that customer. */
  protected async lookUpOrders(): Promise<void> {
    this.forgetOrders();
    const taxId = this.taxId().trim();
    if (this.isInvoice() || !taxId) return;
    const lookup = this.lookups;
    try {
      const orders = await this.billing.ordersOf(taxId);
      if (lookup === this.lookups) this.orders.set(orders);
    } catch {
      if (lookup === this.lookups) this.ordersFailed.set(true);
    }
  }

  private forgetOrders(): void {
    this.lookups++;
    this.orders.set(null);
    this.ordersFailed.set(false);
    this.orderId.set('');
  }

  protected addLine(): void {
    if (this.lines().length < MAX_LINES) this.lines.update((lines) => [...lines, this.emptyLine()]);
  }

  protected removeLine(id: number): void {
    this.lines.update((lines) => (lines.length > 1 ? lines.filter((l) => l.id !== id) : lines));
  }

  protected editLine(id: number, field: 'description' | 'quantity' | 'price', value: string): void {
    this.lines.update((lines) => lines.map((l) => (l.id === id ? { ...l, [field]: value } : l)));
  }

  protected money(cents: number): string {
    return (cents / 100).toLocaleString('en-GB', { style: 'currency', currency: 'EUR' });
  }

  protected async submit(): Promise<void> {
    this.error.set(null);
    this.issued.set(null);
    const form = this.form();
    if (typeof form === 'string') {
      this.error.set(form);
      return;
    }
    this.sending.set(true);
    try {
      const document = await this.billing.issue(this.kind(), form);
      this.issued.set(document);
      await this.download(document);
      this.reset();
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not create the document. Try again.`));
    } finally {
      this.sending.set(false);
    }
  }

  protected async download(document: DocumentSummary): Promise<void> {
    try {
      const blob = await this.documents.download(document.id);
      const url = URL.createObjectURL(blob);
      Object.assign(window.document.createElement('a'), {
        href: url,
        download: document.name,
      }).click();
      URL.revokeObjectURL(url);
    } catch (error) {
      this.error.set(
        errorMessage(error, $localize`Saved, but could not download ${document.name}.`),
      );
    }
  }

  /** The request body, or the message that says what to fix. */
  private form(): BillingForm | string {
    const invoice = this.isInvoice();
    const lines = [];
    for (const [index, line] of this.lines().entries()) {
      const quantity = Number(line.quantity);
      if (!line.description.trim()) return $localize`Line ${index + 1} needs a description.`;
      if (!Number.isInteger(quantity) || quantity < 1) {
        return $localize`Line ${index + 1} needs a whole quantity of 1 or more.`;
      }
      const cents = invoice ? toCents(line.price) : null;
      if (invoice && cents === null)
        return $localize`Line ${index + 1} needs a price such as 12.50.`;
      lines.push({
        description: line.description.trim(),
        quantity,
        ...(invoice ? { unit_price_cents: cents! } : {}),
      });
    }
    const optional = (value: string) => value.trim() || undefined;
    return {
      date: this.date(),
      customer: {
        name: this.customerName().trim(),
        tax_id: this.taxId().trim(),
        address: this.address().trim(),
      },
      lines,
      notes: optional(this.notes()),
      ...(invoice
        ? { due_date: optional(this.dueDate()), tax_rate: Number(this.taxRate()) }
        : {
            number: this.number().trim(),
            delivery_address: optional(this.deliveryAddress()),
            ...(this.orderId() ? { order_id: Number(this.orderId()) } : {}),
          }),
    };
  }

  private reset(): void {
    this.number.set('');
    this.dueDate.set('');
    this.customerName.set('');
    this.taxId.set('');
    this.forgetOrders();
    this.address.set('');
    this.deliveryAddress.set('');
    this.notes.set('');
    this.lines.set([this.emptyLine()]);
  }

  private emptyLine(): LineInput {
    return { id: this.nextLine++, description: '', quantity: '1', price: '' };
  }
}
