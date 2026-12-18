import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../api/api-error';
import { formatPrice } from '../management/shipments/shipments.service';
import { Sale, SellerPanelService } from './seller-panel.service';

const PAGE_SIZE = 50;

/** What each order status means for the seller: only a delivered sale is owed. */
const STATUS: Record<string, string> = {
  registered: $localize`Being prepared`,
  in_logistics: $localize`On its way`,
  delivered: $localize`Delivered`,
  cancelled: $localize`Cancelled`,
  returned: $localize`Returned`,
};

/** The seller's sales (SEL-02): each order line with its commission. */
@Component({
  selector: 'app-seller-sales',
  templateUrl: './seller-sales.html',
  styleUrl: './seller-panel.css',
})
export class SellerSales {
  private readonly panel = inject(SellerPanelService);

  protected readonly sales = signal<Sale[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly hasMore = signal(false);
  protected readonly loadingMore = signal(false);
  protected readonly from = signal('');
  protected readonly to = signal('');
  protected readonly formatPrice = formatPrice;

  constructor() {
    void this.search();
  }

  protected status(sale: Sale): string {
    if (sale.payout_id !== null) return $localize`Paid`;
    return STATUS[sale.order_status] ?? sale.order_status;
  }

  protected async search(): Promise<void> {
    if (this.from() && this.to() && this.from() > this.to()) {
      this.error.set($localize`The start date must be on or before the end date.`);
      return;
    }
    this.sales.set(null);
    this.error.set(null);
    await this.load(0);
  }

  protected async loadMore(): Promise<void> {
    this.loadingMore.set(true);
    await this.load(this.sales()?.length ?? 0);
    this.loadingMore.set(false);
  }

  protected clear(): void {
    this.from.set('');
    this.to.set('');
    void this.search();
  }

  private async load(offset: number): Promise<void> {
    try {
      const page = await this.panel.sales({
        from: this.from() || undefined,
        // The end date is inclusive in the form and exclusive in the API.
        before: this.to() ? nextDay(this.to()) : undefined,
        limit: PAGE_SIZE,
        offset,
      });
      this.sales.set([...(offset ? (this.sales() ?? []) : []), ...page]);
      this.hasMore.set(page.length === PAGE_SIZE);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load your sales. Try again.`));
      if (!offset) this.sales.set([]);
    }
  }
}

/** The day after a `YYYY-MM-DD` date, as `YYYY-MM-DD`. */
export function nextDay(date: string): string {
  const [year, month, day] = date.split('-').map(Number);
  return new Date(Date.UTC(year, month - 1, day + 1)).toISOString().slice(0, 10);
}
