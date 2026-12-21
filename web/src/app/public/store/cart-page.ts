import { Component, computed, inject, signal } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { ApiError, errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { formatPrice } from '../../management/shipments/shipments.service';
import { CartLine, CartService, MAX_QUANTITY } from './cart.service';
import { priceWithVat } from './catalogue.service';
import { StoreOrdersService } from './store-orders.service';
import { StoreHeader } from './store-header';
import { StoreFooter } from './store-footer';

/** The API's refusals, in the customer's words. */
const MESSAGES: Record<string, string> = {
  PRODUCT_UNAVAILABLE: $localize`A product in your cart is no longer for sale. Remove it and try again.`,
  OUT_OF_STOCK: $localize`There is not enough stock of a product in your cart. Lower its quantity.`,
  ADDRESS_REQUIRED: $localize`Add your address, postal code and city in My account before you order.`,
  NO_APPLICABLE_RATE: $localize`The order is too heavy to send in one parcel. Split it into smaller orders.`,
};

/**
 * The store cart and its checkout (PUB-07). The cart needs no login, but
 * placing the order needs a customer account (PO, December 17): the visitor
 * logs in and comes back here with the cart intact.
 */
@Component({
  selector: 'app-cart-page',
  imports: [RouterLink, StoreHeader, StoreFooter],
  templateUrl: './cart-page.html',
  styleUrl: './store.css',
  styles: `
    .lines {
      width: 100%;
      border-collapse: collapse;
    }
    .lines th,
    .lines td {
      padding: 0.5rem;
      border-bottom: 1px solid var(--border);
      text-align: left;
    }
    .lines input {
      width: 5rem;
    }
    .total {
      font-size: 1.25rem;
      font-weight: 600;
    }
  `,
  host: { class: 'brand-store' },
})
export class CartPage {
  private readonly orders = inject(StoreOrdersService);
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  protected readonly cart = inject(CartService);

  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly loggedIn = computed(() => this.auth.user() !== null);
  protected readonly isCustomer = computed(() => this.auth.user()?.type === 'customer');
  protected readonly formatPrice = formatPrice;
  protected readonly priceWithVat = priceWithVat;
  protected readonly quantityOf = (name: string) => $localize`Quantity of ${name}:name:`;
  protected readonly maxQuantity = MAX_QUANTITY;

  protected change(line: CartLine, value: string): void {
    this.cart.setQuantity(line.product, Number(value));
  }

  protected async checkout(): Promise<void> {
    if (this.busy() || this.cart.lines().length === 0) return;
    if (!this.loggedIn()) {
      await this.router.navigate(['/login'], { queryParams: { returnUrl: '/store/cart' } });
      return;
    }
    if (!this.isCustomer()) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      const placed = await this.orders.place(
        this.cart.lines().map((line) => ({ product_id: line.product.id, quantity: line.quantity })),
      );
      this.cart.clear();
      await this.router.navigate(['/store/orders', placed.order.id], { state: { placed } });
    } catch (error) {
      const known = error instanceof ApiError ? MESSAGES[error.code] : undefined;
      this.error.set(
        known ?? errorMessage(error, $localize`Could not place the order. Try again.`),
      );
    } finally {
      this.busy.set(false);
    }
  }
}
