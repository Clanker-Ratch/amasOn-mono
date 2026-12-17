import { Injectable, computed, signal } from '@angular/core';
import { CatalogueProduct, priceWithVat } from './catalogue.service';

/** What the cart keeps of a product: enough to show it without the API. */
export type CartProduct = Pick<CatalogueProduct, 'id' | 'name' | 'price_cents' | 'vat_rate'>;

export interface CartLine {
  readonly product: CartProduct;
  readonly quantity: number;
}

/** Same limit as the API's order lines. */
export const MAX_QUANTITY = 1_000_000;
const MAX_LINES = 100;
const STORAGE_KEY = 'amason.cart';

/**
 * The store cart (PUB-07). Browsing and filling it need no login, so it
 * lives in the browser (`localStorage`) and survives a reload or the login
 * before checkout. The API checks the products and prices again when the
 * order is placed.
 */
@Injectable({ providedIn: 'root' })
export class CartService {
  private readonly items = signal<readonly CartLine[]>(load());

  readonly lines = this.items.asReadonly();
  readonly count = computed(() => this.items().reduce((sum, line) => sum + line.quantity, 0));
  /** With VAT, without shipping: the API prices the shipment at checkout. */
  readonly total = computed(() =>
    this.items().reduce((sum, line) => sum + priceWithVat(line.product) * line.quantity, 0),
  );

  /** Adds to the line of the product, or opens one. */
  add(product: CartProduct, quantity = 1): void {
    const current = this.items().find((line) => line.product.id === product.id);
    if (!current && this.items().length >= MAX_LINES) return;
    this.setQuantity(product, (current?.quantity ?? 0) + quantity);
  }

  /** A quantity below 1 removes the line. */
  setQuantity(product: CartProduct, quantity: number): void {
    const value = Math.min(Math.trunc(quantity), MAX_QUANTITY);
    const others = this.items().filter((line) => line.product.id !== product.id);
    const kept = {
      id: product.id,
      name: product.name,
      price_cents: product.price_cents,
      vat_rate: product.vat_rate,
    };
    const index = this.items().findIndex((line) => line.product.id === product.id);
    if (!(value >= 1)) {
      this.save(others);
    } else if (index < 0) {
      this.save([...others, { product: kept, quantity: value }]);
    } else {
      const lines = [...this.items()];
      lines[index] = { product: kept, quantity: value };
      this.save(lines);
    }
  }

  remove(productId: number): void {
    this.save(this.items().filter((line) => line.product.id !== productId));
  }

  clear(): void {
    this.save([]);
  }

  private save(lines: readonly CartLine[]): void {
    this.items.set(lines);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(lines));
    } catch {
      // Private mode or a full storage: the cart still works until the tab closes.
    }
  }
}

/** The saved cart, dropping anything that is not a valid line. */
function load(): CartLine[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]');
    return Array.isArray(saved) ? saved.filter(isLine).slice(0, MAX_LINES) : [];
  } catch {
    return [];
  }
}

function isLine(value: unknown): value is CartLine {
  const line = value as CartLine | null;
  const product = line?.product;
  return (
    !!product &&
    Number.isInteger(product.id) &&
    typeof product.name === 'string' &&
    Number.isInteger(product.price_cents) &&
    typeof product.vat_rate === 'number' &&
    Number.isInteger(line.quantity) &&
    line.quantity >= 1 &&
    line.quantity <= MAX_QUANTITY
  );
}
