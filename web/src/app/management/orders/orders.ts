import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { DocumentsService } from '../documents/documents.service';
import { OrderRow, ReportsService } from '../reports/reports.service';
import {
  CustomerChoice,
  ManualOrder,
  OrdersService,
  PlacedOrder,
  ProductChoice,
} from './orders.service';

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
  templateUrl: './orders.html',
  styleUrl: './orders.css',
})
export class Orders {
  protected readonly aria = {
    quantity: (product: string) => $localize`Quantity of ${product}`,
  };

  private readonly orders = inject(OrdersService);
  private readonly reports = inject(ReportsService);
  private readonly documents = inject(DocumentsService);

  protected readonly customerQuery = signal('');
  protected readonly customerResults = signal<CustomerChoice[] | null>(null);
  protected readonly customer = signal<CustomerChoice | null>(null);

  protected readonly productQuery = signal('');
  protected readonly productResults = signal<ProductChoice[] | null>(null);
  protected readonly lines = signal<CartLine[]>([]);

  protected readonly channel = signal<ManualOrder['channel']>('phone');
  protected readonly notes = signal('');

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
      return `${customer.name} has no full address. Complete it in Customers first.`;
    }
    if (this.lines().length === 0) return $localize`Add at least one product.`;
    const lines = [];
    for (const line of this.lines()) {
      const quantity = Number(line.quantity);
      if (!Number.isInteger(quantity) || quantity < 1) {
        return `${line.product.name} needs a whole quantity of 1 or more.`;
      }
      lines.push({ product_id: line.product.id, quantity });
    }
    const notes = this.notes().trim();
    return {
      customer_id: customer.id,
      channel: this.channel(),
      ...(notes ? { notes } : {}),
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
  }

  private async loadRecent(): Promise<void> {
    try {
      this.recent.set(await this.reports.orders({ limit: RECENT_ORDERS, offset: 0 }));
    } catch {
      this.recent.set([]);
    }
  }
}
