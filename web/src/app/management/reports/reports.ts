import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { formatPrice, ShipmentsService, Customer } from '../shipments/shipments.service';
import { ordersToCsv } from './orders-csv';
import {
  OrderFilters,
  OrderRow,
  REPORT_EXPORT_MAX,
  REPORT_PAGE_SIZE,
  ReportsService,
} from './reports.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** The day after `YYYY-MM-DD`: the end date is inclusive in the form and exclusive in the API. */
function nextDay(date: string): string {
  const [year, month, day] = date.split('-').map(Number);
  const next = new Date(Date.UTC(year, month - 1, day + 1));
  return next.toISOString().slice(0, 10);
}

/**
 * Report of orders (INF-04): the history of orders filtered by customer and
 * dates, with its totals, and an export to CSV of everything that matches.
 * Cancelled and returned orders are listed but not added to the totals.
 */
@Component({
  selector: 'app-reports',
  imports: [StackedTable],
  templateUrl: './reports.html',
  styleUrl: './reports.css',
})
export class Reports {
  private readonly service = inject(ReportsService);
  private readonly shipments = inject(ShipmentsService);

  protected readonly formatPrice = formatPrice;

  protected readonly customers = signal<Customer[]>([]);
  protected readonly customerId = signal('');
  protected readonly from = signal('');
  protected readonly to = signal('');

  protected readonly orders = signal<OrderRow[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly hasMore = signal(false);
  protected readonly loadingMore = signal(false);
  protected readonly exporting = signal(false);

  constructor() {
    // The customer list needs a permission that sales may not have: without
    // it the report still works, only without the customer filter.
    this.shipments.customers().then(
      (customers) => this.customers.set(customers),
      () => undefined,
    );
    void this.search();
  }

  protected async search(): Promise<void> {
    if (this.from() && this.to() && this.from() > this.to()) {
      this.error.set($localize`The start date must be on or before the end date.`);
      return;
    }
    this.orders.set(null);
    this.error.set(null);
    await this.load(0);
  }

  protected async loadMore(): Promise<void> {
    this.loadingMore.set(true);
    await this.load(this.orders()?.length ?? 0);
    this.loadingMore.set(false);
  }

  protected clear(): void {
    this.customerId.set('');
    this.from.set('');
    this.to.set('');
    void this.search();
  }

  /** Sum of what counts as sold: cancelled and returned orders are left out. */
  protected total(field: 'base_cents' | 'tax_cents' | 'total_cents'): number {
    return (this.orders() ?? [])
      .filter((order) => order.status !== 'cancelled' && order.status !== 'returned')
      .reduce((sum, order) => sum + order[field], 0);
  }

  protected async exportCsv(): Promise<void> {
    this.exporting.set(true);
    this.error.set(null);
    try {
      const all: OrderRow[] = [];
      for (;;) {
        const page = await this.service.orders(this.filters(all.length));
        all.push(...page);
        if (page.length < REPORT_PAGE_SIZE) break;
        if (all.length >= REPORT_EXPORT_MAX) {
          this.error.set(
            $localize`The export has the first ${REPORT_EXPORT_MAX} orders. Narrow the dates to get the rest.`,
          );
          break;
        }
      }
      this.download(ordersToCsv(all));
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not export the orders. Try again.`));
    } finally {
      this.exporting.set(false);
    }
  }

  private download(csv: string): void {
    const url = URL.createObjectURL(new Blob([csv], { type: 'text/csv;charset=utf-8' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = `orders-${new Date().toISOString().slice(0, 10)}.csv`;
    link.click();
    URL.revokeObjectURL(url);
  }

  private filters(offset: number): OrderFilters {
    return {
      customer_id: this.customerId() ? Number(this.customerId()) : undefined,
      from: this.from() || undefined,
      before: this.to() ? nextDay(this.to()) : undefined,
      limit: REPORT_PAGE_SIZE,
      offset,
    };
  }

  private async load(offset: number): Promise<void> {
    try {
      const page = await this.service.orders(this.filters(offset));
      this.orders.set([...(offset ? (this.orders() ?? []) : []), ...page]);
      this.hasMore.set(page.length === REPORT_PAGE_SIZE);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the orders. Try again.`));
      if (!offset) this.orders.set([]);
    }
  }
}
