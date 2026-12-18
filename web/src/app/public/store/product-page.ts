import { StoreHeader } from './store-header';
import { StoreFooter } from './store-footer';
import { Component, effect, inject, input, numberAttribute, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { formatPrice } from '../../management/shipments/shipments.service';
import { CartService } from './cart.service';
import { CatalogueProduct, CatalogueService, priceWithVat } from './catalogue.service';

/** Product page of the store (PUB-05), without login. */
@Component({
  selector: 'app-product-page',
  imports: [RouterLink, StoreHeader, StoreFooter],
  templateUrl: './product-page.html',
  styleUrl: './store.css',
  styles: `
    .product {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
      gap: 1.5rem;
    }
    .initial {
      display: grid;
      place-items: center;
      aspect-ratio: 4 / 3;
      border-radius: 10px;
      background: var(--brand-light);
      color: var(--brand-dark);
      font-size: 5rem;
      font-weight: 600;
    }
    .price {
      margin: 0.5rem 0 0;
      font-size: 1.75rem;
      font-weight: 600;
      color: var(--brand-dark);
    }
    .description {
      white-space: pre-line;
    }
  `,
  host: { class: 'brand-store' },
})
export class ProductPage {
  private readonly catalogue = inject(CatalogueService);
  protected readonly cart = inject(CartService);

  /** The `:id` of the route, bound by the router. */
  readonly id = input.required<number, unknown>({ transform: (value) => numberAttribute(value) });

  /** `undefined` while loading, `null` when the product is not for sale. */
  protected readonly product = signal<CatalogueProduct | null | undefined>(undefined);
  protected readonly error = signal<string | null>(null);
  /** Whether this product went into the cart on this page. */
  protected readonly added = signal(false);
  protected readonly formatPrice = formatPrice;
  protected readonly priceWithVat = priceWithVat;

  private request = 0;

  constructor() {
    effect(() => void this.load(this.id()));
  }

  protected addToCart(product: CatalogueProduct): void {
    this.cart.add(product);
    this.added.set(true);
  }

  private async load(id: number): Promise<void> {
    const request = ++this.request;
    this.product.set(undefined);
    this.error.set(null);
    this.added.set(false);
    // A malformed id in the address cannot be a product.
    if (!Number.isInteger(id) || id <= 0) {
      this.product.set(null);
      return;
    }
    try {
      const product = await this.catalogue.product(id);
      if (request === this.request) this.product.set(product);
    } catch {
      if (request === this.request)
        this.error.set($localize`Could not load the product. Try again later.`);
    }
  }
}
