import { Component, input } from '@angular/core';
import { RouterLink } from '@angular/router';
import { formatPrice } from '../../management/shipments/shipments.service';
import { CatalogueProduct, priceWithVat } from './catalogue.service';

/** One product in a grid of the store, linking to its page. */
@Component({
  selector: 'app-product-card',
  imports: [RouterLink],
  template: `
    @let item = product();
    <a class="product card" [routerLink]="['/store/products', item.id]">
      <span class="initial" aria-hidden="true">{{ item.name.charAt(0) }}</span>
      <strong class="name">{{ item.name }}</strong>
      <span class="hint">{{ item.seller }}</span>
      <span class="price">{{ formatPrice(priceWithVat(item)) }}</span>
      @if (!item.in_stock) {
        <span class="hint" i18n>Out of stock</span>
      }
    </a>
  `,
  styles: `
    .product {
      display: grid;
      gap: 0.25rem;
      height: 100%;
      box-sizing: border-box;
      margin: 0;
      color: inherit;
      text-decoration: none;
    }
    .product:hover,
    .product:focus-visible {
      border-color: var(--brand);
    }
    .initial {
      display: grid;
      place-items: center;
      aspect-ratio: 4 / 3;
      margin-bottom: 0.5rem;
      border-radius: 8px;
      background: var(--brand-light);
      color: var(--brand-dark);
      font-size: 2.5rem;
      font-weight: 600;
    }
    .price {
      font-weight: 600;
      color: var(--brand-dark);
    }
  `,
})
export class ProductCard {
  readonly product = input.required<CatalogueProduct>();

  protected readonly formatPrice = formatPrice;
  protected readonly priceWithVat = priceWithVat;
}
