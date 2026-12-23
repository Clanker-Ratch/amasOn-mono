import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { PickupPoint, PickupPointsService } from '../../public/pickup-points/pickup-points.service';
import { DocumentsService } from '../documents/documents.service';
import { OrderRow, ReportsService } from '../reports/reports.service';
import {
  CustomerChoice,
  ManualOrder,
  OrdersService,
  PlacedOrder,
  ProductChoice,
} from './orders.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** One product in the order being written. */
interface CartLine {
  readonly product: ProductChoice;
  quantity: string;
}

const RECENT_ORDERS = 20;

/**
 * Manual orders (PED-03): a customer calls or writes and the employee places
 * the order for them. Sending it creates the shipment for logistics, the
 * invoice in Documents and the mail to the customer. It needs `orders.manage`;
 * the API checks it again.
 */
@Component({
  selector: 'app-orders',
  imports: [StackedTable],
  templateUrl: './orders.html',
  styleUrl: './orders.css',
})
export class Orders {
  protected readonly aria = {
    warehouse: $localize`Warehouse`,
    customerAddress: $localize`Customer address`,
    quantity: (product: string) => $localize`Quantity of ${product}`,
  };

  private readonly orders = inject(OrdersService);
  private readonly reports = inject(ReportsService);
  private readonly documents = inject(DocumentsService);
  private readonly pickupPoints = inject(PickupPointsService);

  protected readonly customerQuery = signal('');
  protected readonly customerResults = signal<CustomerChoice[] | null>(null);
  protected readonly customer = signal<CustomerChoice | null>(null);

  protected readonly productQuery = signal('');
  protected readonly productResults = signal<ProductChoice[] | null>(null);
  protected readonly lines = signal<CartLine[]>([]);

  protected readonly channel = signal<ManualOrder['channel']>('phone');
  protected readonly notes = signal('');
  protected readonly points = signal<PickupPoint[]>([]);
  protected readonly origin = signal<number | null>(null);
  protected readonly destination = signal<number | null>(null);
  protected readonly editingPoints = signal<OrderRow | null>(null);
  protected readonly editOrigin = signal<number | null>(null);
  protected readonly editDestination = signal<number | null>(null);

  protected readonly sending = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly placed = signal<PlacedOrder | null>(null);
  protected readonly recent = signal<OrderRow[] | null>(null);

  /** The products with VAT, before shipping, which the API adds. */
  protected readonly productsTotal = computed(() => {
    const byRate = new Map<number, number>();
    for (const line of this.lines()) {
      const quantity = Number(line.quantity);
      if (!Number.isInteger(quantity) || quantity < 1) return null;
      const rate = line.product.vat_rate;
      byRate.set(rate, (byRate.get(rate) ?? 0) + line.product.price_cents * quantity);
    }
    let total = 0;
    for (const [rate, base] of byRate) total += base + Math.round((base * rate) / 100);
    return total;
  });

  constructor() {
    void this.loadRecent();
    void this.pickupPoints.active().then(
      (points) => this.points.set(points),
      () => this.error.set($localize`Could not load pickup points.`),
    );
  }

  protected pointId(raw: string): number | null {
    return raw ? Number(raw) : null;
  }

  protected pointName(id: number | null | undefined, fallback: string): string {
    if (id == null) return fallback;
    return this.points().find((point) => point.id === id)?.name ?? `#${id}`;
  }

  protected editPoints(order: OrderRow): void {
    this.editOrigin.set(order.origin_pickup_point_id ?? null);
    this.editDestination.set(order.destination_pickup_point_id ?? null);
    this.editingPoints.set(order);
  }

  protected async savePoints(): Promise<void> {
    const order = this.editingPoints();
    if (!order) return;
    const origin = this.editOrigin();
    const destination = this.editDestination();
    if (origin != null && origin === destination) {
      this.error.set($localize`Choose different origin and destination pickup points.`);
      return;
    }
    this.error.set(null);
    try {
      await this.orders.updatePoints(order.id, origin, destination);
      this.editingPoints.set(null);
      await this.loadRecent();
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not change order pickup points.`));
    }
  }

  protected async searchCustomers(): Promise<void> {
    this.error.set(null);
    try {
      this.customerResults.set(await this.orders.customers(this.customerQuery()));
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not search the customers. Try again.`));
    }
  }

  protected chooseCustomer(customer: CustomerChoice): void {
    this.customer.set(customer);
    this.customerResults.set(null);
  }

  protected async searchProducts(): Promise<void> {
    this.error.set(null);
    try {
      this.productResults.set(await this.orders.products(this.productQuery()));
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not search the products. Try again.`));
    }
  }

  /** A product already in the order gets one more unit instead of a second line. */
  protected addProduct(product: ProductChoice): void {
    this.lines.update((lines) => {
      const existing = lines.find((line) => line.product.id === product.id);
      if (!existing) return [...lines, { product, quantity: '1' }];
      return lines.map((line) =>
        line === existing ? { ...line, quantity: String((Number(line.quantity) || 0) + 1) } : line,
      );
    });
  }

  protected setQuantity(productId: number, quantity: string): void {
    this.lines.update((lines) =>
      lines.map((line) => (line.product.id === productId ? { ...line, quantity } : line)),
    );
  }

  protected removeLine(productId: number): void {
    this.lines.update((lines) => lines.filter((line) => line.product.id !== productId));
  }

  protected money(cents: number): string {
    return (cents / 100).toLocaleString('en-GB', { style: 'currency', currency: 'EUR' });
  }

  protected async submit(): Promise<void> {
    this.error.set(null);
    this.placed.set(null);
    const order = this.order();
    if (typeof order === 'string') {
      this.error.set(order);
      return;
    }
    this.sending.set(true);
    try {
      this.placed.set(await this.orders.place(order));
      this.reset();
      void this.loadRecent();
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not place the order. Try again.`));
    } finally {
      this.sending.set(false);
    }
  }

  protected async downloadInvoice(placed: PlacedOrder): Promise<void> {
    try {
      const blob = await this.documents.download(placed.invoice.document_id);
      const url = URL.createObjectURL(blob);
      Object.assign(window.document.createElement('a'), {
        href: url,
        download: placed.invoice.name,
      }).click();
      URL.revokeObjectURL(url);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not download ${placed.invoice.name}.`));
    }
  }

  /** The request body, or the message that says what to fix. */
  private order(): ManualOrder | string {
    const customer = this.customer();
    if (!customer) return $localize`Choose the customer first.`;
    if (!customer.can_ship) {
      return $localize`${customer.name} has no full address. Complete it in Customers first.`;
    }
    if (this.lines().length === 0) return $localize`Add at least one product.`;
    const lines = [];
    for (const line of this.lines()) {
      const quantity = Number(line.quantity);
      if (!Number.isInteger(quantity) || quantity < 1) {
        return $localize`${line.product.name} needs a whole quantity of 1 or more.`;
      }
      lines.push({ product_id: line.product.id, quantity });
    }
    const origin = this.origin();
    const destination = this.destination();
    if (origin != null && origin === destination)
      return $localize`Choose different origin and destination pickup points.`;
    const notes = this.notes().trim();
    return {
      customer_id: customer.id,
      channel: this.channel(),
      ...(notes ? { notes } : {}),
      ...(origin != null ? { origin_pickup_point_id: origin } : {}),
      ...(destination != null ? { destination_pickup_point_id: destination } : {}),
      lines,
    };
  }

  private reset(): void {
    this.customer.set(null);
    this.customerQuery.set('');
    this.productQuery.set('');
    this.productResults.set(null);
    this.lines.set([]);
    this.notes.set('');
    this.origin.set(null);
    this.destination.set(null);
  }

  private async loadRecent(): Promise<void> {
    try {
      this.recent.set(await this.reports.orders({ limit: RECENT_ORDERS, offset: 0 }));
    } catch {
      this.recent.set([]);
    }
  }
}
