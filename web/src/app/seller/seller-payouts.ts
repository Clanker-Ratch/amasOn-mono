import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../api/api-error';
import { startOfDay } from '../management/audit-log/audit-log.service';
import { formatSentAt } from '../management/mail/mail.service';
import { formatPrice } from '../management/shipments/shipments.service';
import { PendingAmount, SellerPanelService, SellerPayout } from './seller-panel.service';

const PAGE_SIZE = 50;

/** What the seller is owed and the payouts already made to it (SEL-02). */
@Component({
  selector: 'app-seller-payouts',
  templateUrl: './seller-payouts.html',
  styleUrl: './seller-panel.css',
})
export class SellerPayouts {
  private readonly panel = inject(SellerPanelService);

  protected readonly pending = signal<PendingAmount | null>(null);
  protected readonly payouts = signal<SellerPayout[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly hasMore = signal(false);
  protected readonly loadingMore = signal(false);
  protected readonly from = signal('');
  protected readonly to = signal('');
  protected readonly formatPrice = formatPrice;
  protected readonly formatPaidAt = formatSentAt;

  constructor() {
    void this.search();
  }

  protected async search(): Promise<void> {
    if (this.from() && this.to() && this.from() > this.to()) {
      this.error.set($localize`The start date must be on or before the end date.`);
      return;
    }
    this.payouts.set(null);
    this.error.set(null);
    await this.load(0);
  }

  protected async loadMore(): Promise<void> {
    this.loadingMore.set(true);
    await this.load(this.payouts()?.length ?? 0);
    this.loadingMore.set(false);
  }

  protected clear(): void {
    this.from.set('');
    this.to.set('');
    void this.search();
  }

  private async load(offset: number): Promise<void> {
    try {
      const result = await this.panel.payouts({
        from: this.from() ? startOfDay(this.from()) : undefined,
        // The end date is inclusive in the form and exclusive in the API.
        before: this.to() ? startOfDay(this.to(), 1) : undefined,
        limit: PAGE_SIZE,
        offset,
      });
      this.pending.set(result.pending);
      this.payouts.set([...(offset ? (this.payouts() ?? []) : []), ...result.payouts]);
      this.hasMore.set(result.payouts.length === PAGE_SIZE);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load your payouts. Try again.`));
      if (!offset) this.payouts.set([]);
    }
  }
}
