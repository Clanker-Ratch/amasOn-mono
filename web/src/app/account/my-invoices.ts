import { DatePipe } from '@angular/common';
import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../api/api-error';
import { formatPrice } from '../management/shipments/shipments.service';
import { AccountService, CustomerInvoice } from './account.service';

const STATUS_LABELS: Readonly<Record<string, string>> = {
  pending: $localize`Pending payment`,
  paid: $localize`Paid`,
  overdue: $localize`Overdue`,
  voided: $localize`Voided`,
};

/** The customer's invoices, to download, in *My account*. */
@Component({
  selector: 'app-my-invoices',
  imports: [DatePipe],
  template: `
    <h2 id="my-invoices" i18n>My invoices</h2>
    @if (failed()) {
      <p class="error" role="alert" i18n>Could not load your invoices. Try again later.</p>
    } @else if (invoices(); as invoices) {
      @if (invoices.length === 0) {
        <p class="card hint" i18n>You have no invoices yet.</p>
      } @else {
        <ul aria-labelledby="my-invoices">
          @for (invoice of invoices; track invoice.id) {
            <li class="card">
              <div>
                <strong>{{ invoice.number }}</strong>
                @if (invoice.status; as status) {
                  <span class="badge">{{ label(status) }}</span>
                }
                <p class="hint">
                  {{ invoice.date | date: 'mediumDate' }} · {{ formatPrice(invoice.total_cents) }}
                </p>
              </div>
              <button
                type="button"
                class="secondary"
                [disabled]="busy()"
                [attr.aria-label]="downloadName(invoice.number)"
                (click)="download(invoice)"
                i18n
              >
                Download PDF
              </button>
            </li>
          }
        </ul>
      }
      @if (error(); as message) {
        <p class="error" role="alert">{{ message }}</p>
      }
    } @else {
      <p class="hint" i18n>Loading your invoices…</p>
    }
  `,
  styleUrl: './account-list.css',
})
export class MyInvoices {
  private readonly account = inject(AccountService);

  protected readonly invoices = signal<CustomerInvoice[] | null>(null);
  protected readonly failed = signal(false);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly formatPrice = formatPrice;
  protected readonly downloadName = (number: string) =>
    $localize`Download invoice ${number}:number:`;

  constructor() {
    this.account.invoices().then(
      (invoices) => this.invoices.set(invoices),
      () => this.failed.set(true),
    );
  }

  protected label(status: string): string {
    return STATUS_LABELS[status] ?? status;
  }

  protected async download(invoice: CustomerInvoice): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    try {
      const blob = await this.account.invoicePdf(invoice.id);
      const link = document.createElement('a');
      link.href = URL.createObjectURL(blob);
      link.download = `${invoice.number}.pdf`;
      link.click();
      URL.revokeObjectURL(link.href);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not download the invoice. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
