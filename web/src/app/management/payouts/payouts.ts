import { Component, inject, signal } from '@angular/core';
import { ApiError, errorMessage, hasStatus } from '../../api/api-error';
import { startOfDay } from '../audit-log/audit-log.service';
import { formatSentAt } from '../mail/mail.service';
import { formatPrice } from '../shipments/shipments.service';
import {
  PAYOUT_PAGE_SIZE,
  Payout,
  PayoutsService,
  PendingPayout,
  TRANSFER_REFERENCE_MAX,
} from './payouts.service';
import { StackedTable } from '../stacked-table/stacked-table';

type Tab = 'pending' | 'history';

/** Who the history is narrowed to, picked by clicking a seller in it. */
interface SellerFilter {
  readonly id: number;
  readonly name: string;
}

/**
 * Seller payouts (PAG-05): what administration owes each seller, sale minus
 * commission, and the payouts already made. Marking a payout as paid only
 * records the bank transfer; the money moves outside the application.
 */
@Component({
  selector: 'app-payouts',
  imports: [StackedTable],
  templateUrl: './payouts.html',
  styleUrl: './payouts.css',
})
export class Payouts {
  private readonly service = inject(PayoutsService);

  protected readonly tab = signal<Tab>('pending');
  protected readonly formatPrice = formatPrice;
  protected readonly formatDate = formatSentAt;
  protected readonly referenceMax = TRANSFER_REFERENCE_MAX;

  protected readonly pending = signal<PendingPayout[] | null>(null);
  protected readonly pendingError = signal<string | null>(null);
  /** The seller being paid, while its confirmation is open. */
  protected readonly paying = signal<PendingPayout | null>(null);
  protected readonly reference = signal('');
  protected readonly referenceError = signal<string | null>(null);
  protected readonly saving = signal(false);
  protected readonly notice = signal<string | null>(null);

  protected readonly history = signal<Payout[] | null>(null);
  protected readonly historyError = signal<string | null>(null);
  protected readonly loadingMore = signal(false);
  /** False once a page came back shorter than a full one. */
  protected readonly hasMore = signal(false);
  protected readonly seller = signal<SellerFilter | null>(null);
  protected readonly from = signal('');
  protected readonly to = signal('');

  constructor() {
    void this.loadPending();
  }

  protected show(tab: Tab): void {
    this.tab.set(tab);
    if (tab === 'history' && this.history() === null) void this.search();
  }

  protected async loadPending(): Promise<void> {
    this.pending.set(null);
    this.pendingError.set(null);
    try {
      this.pending.set(await this.service.pending());
    } catch (error) {
      this.pendingError.set(
        errorMessage(error, $localize`Could not load the pending payouts. Try again.`),
      );
      this.pending.set([]);
    }
  }

  protected startPaying(payout: PendingPayout): void {
    this.paying.set(payout);
    this.reference.set('');
    this.referenceError.set(null);
    this.notice.set(null);
  }

  protected cancelPaying(): void {
    this.paying.set(null);
  }

  protected async confirmPaid(): Promise<void> {
    const payout = this.paying();
    if (!payout || this.saving()) return;
    const reference = this.reference().trim();
    if (!reference || reference.length > TRANSFER_REFERENCE_MAX) {
      this.referenceError.set(
        $localize`Enter the transfer reference (1 to ${TRANSFER_REFERENCE_MAX} characters).`,
      );
      return;
    }
    this.referenceError.set(null);
    this.saving.set(true);
    try {
      const paid = await this.service.markPaid({
        collaborator_id: payout.collaborator_id,
        transfer_reference: reference,
        amount_cents: payout.amount_cents,
      });
      this.paying.set(null);
      this.pending.update((rows) =>
        (rows ?? []).filter((row) => row.collaborator_id !== payout.collaborator_id),
      );
      this.notice.set(
        $localize`Payout of ${formatPrice(paid.amount_cents)} to ${paid.trade_name} recorded.`,
      );
      // The history is loaded again the next time it is opened.
      this.history.set(null);
    } catch (error) {
      if (hasStatus(error, 400) || isCode(error, 'PAYOUT_REFERENCE_TAKEN')) {
        // The reference is not valid or another payout already uses it: the
        // user fixes it without leaving the dialog.
        this.referenceError.set(
          errorMessage(error, $localize`The transfer reference is not valid.`),
        );
      } else if (hasStatus(error, 409)) {
        // The amount changed or it was already paid:
        // the list is reloaded so nobody pays an amount they did not see.
        this.paying.set(null);
        await this.loadPending();
        this.pendingError.set(
          errorMessage(
            error,
            $localize`The payout changed in the meantime. Check the list and try again.`,
          ),
        );
      } else {
        this.referenceError.set(
          errorMessage(error, $localize`Could not record the payout. Try again.`),
        );
      }
    } finally {
      this.saving.set(false);
    }
  }

  /** Loads the first page of the history again with the current filters. */
  protected async search(): Promise<void> {
    if (this.from() && this.to() && this.from() > this.to()) {
      this.historyError.set($localize`The start date must be on or before the end date.`);
      return;
    }
    this.history.set(null);
    this.historyError.set(null);
    await this.loadHistory(0);
  }

  protected async loadMore(): Promise<void> {
    this.loadingMore.set(true);
    await this.loadHistory(this.history()?.length ?? 0);
    this.loadingMore.set(false);
  }

  protected filterBySeller(payout: Payout): void {
    this.seller.set({ id: payout.collaborator_id, name: payout.trade_name });
    void this.search();
  }

  protected clearSeller(): void {
    this.seller.set(null);
    void this.search();
  }

  protected clearFilters(): void {
    this.seller.set(null);
    this.from.set('');
    this.to.set('');
    void this.search();
  }

  private async loadHistory(offset: number): Promise<void> {
    try {
      const page = await this.service.history({
        collaborator: this.seller()?.id,
        from: this.from() ? startOfDay(this.from()) : undefined,
        // The end date is inclusive in the form and exclusive in the API.
        before: this.to() ? startOfDay(this.to(), 1) : undefined,
        limit: PAYOUT_PAGE_SIZE,
        offset,
      });
      this.history.set([...(offset ? (this.history() ?? []) : []), ...page]);
      this.hasMore.set(page.length === PAYOUT_PAGE_SIZE);
    } catch (error) {
      this.historyError.set(
        errorMessage(error, $localize`Could not load the payout history. Try again.`),
      );
      if (!offset) this.history.set([]);
    }
  }
}

function isCode(error: unknown, code: string): boolean {
  return error instanceof ApiError && error.code === code;
}
