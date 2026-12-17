import { LanguageSelector } from '../../language/language-selector';
import { Component, effect, inject, input, numberAttribute, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { formatPrice } from '../../management/shipments/shipments.service';
import { CatalogueProduct, CatalogueService, priceWithVat } from './catalogue.service';

/** Product page of the store (PUB-05), without login. */
@Component({
  selector: 'app-product-page',
  imports: [RouterLink, LanguageSelector],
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

  /** The `:id` of the route, bound by the router. */
  readonly id = input.required<number, unknown>({ transform: (value) => numberAttribute(value) });

  /** `undefined` while loading, `null` when the product is not for sale. */
  protected readonly product = signal<CatalogueProduct | null | undefined>(undefined);
  protected readonly error = signal<string | null>(null);
  protected readonly formatPrice = formatPrice;
  protected readonly priceWithVat = priceWithVat;

  private request = 0;

  constructor() {
    effect(() => void this.load(this.id()));
  }

  private async load(id: number): Promise<void> {
    const request = ++this.request;
    this.product.set(undefined);
    this.error.set(null);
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
