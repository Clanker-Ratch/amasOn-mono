import { Component, computed, effect, inject, signal, untracked } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { ApiError, errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { formatPrice } from '../../management/shipments/shipments.service';
import { CartLine, CartService, MAX_QUANTITY } from './cart.service';
import { priceWithVat } from './catalogue.service';
import { CustomerAddress, StoreOrdersService } from './store-orders.service';
import { StoreHeader } from './store-header';
import { StoreFooter } from './store-footer';

/** The API's refusals, in the customer's words. */
const MESSAGES: Record<string, string> = {
  PRODUCT_UNAVAILABLE: $localize`A product in your cart is no longer for sale. Remove it and try again.`,
  OUT_OF_STOCK: $localize`There is not enough stock of a product in your cart. Lower its quantity.`,
  ADDRESS_REQUIRED: $localize`Add the address where we send your order.`,
  SELLER_ADDRESS_REQUIRED: $localize`:@@storeSellerAddressRequired:A seller needs to complete their collection address before you can buy their products.`,
  NO_APPLICABLE_RATE: $localize`:@@storeSellerParcelRate:One seller's parcel is too large or heavy. Reduce the quantities or split the order.`,
};

/**
 * The store cart and its checkout (PUB-07). The cart needs no login, but
 * placing the order needs a customer account (PO, December 17): the visitor
 * logs in and comes back here with the cart intact. A customer without a
 * complete address fills it in here, and it is saved to their account before
 * the order is placed (issue 516).
 */
@Component({
  selector: 'app-cart-page',
  imports: [ReactiveFormsModule, RouterLink, StoreHeader, StoreFooter],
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
    .address {
      max-width: 36rem;
    }
    .address .fields {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr));
      gap: 0.75rem;
    }
  `,
  host: { class: 'brand-store' },
})
export class CartPage {
  private readonly orders = inject(StoreOrdersService);
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  protected readonly cart = inject(CartService);
  private readonly fb = inject(NonNullableFormBuilder);

  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly loggedIn = computed(() => this.auth.user() !== null);
  protected readonly isCustomer = computed(() => this.auth.user()?.type === 'customer');
  protected readonly formatPrice = formatPrice;
  protected readonly priceWithVat = priceWithVat;
  protected readonly quantityOf = (name: string) => $localize`Quantity of ${name}:name:`;
  protected readonly maxQuantity = MAX_QUANTITY;
  /** Whether the cart asks for the address before placing the order. */
  protected readonly needsAddress = signal(false);
  protected readonly address = this.fb.group({
    address: ['', [Validators.required, Validators.maxLength(200), Validators.pattern(/\S/)]],
    postal_code: ['', [Validators.required, Validators.pattern(/^\s*\d{5}\s*$/)]],
    city: ['', [Validators.required, Validators.maxLength(80), Validators.pattern(/\S/)]],
  });

  constructor() {
    effect(() => {
      if (this.isCustomer()) untracked(() => void this.loadAddress());
    });
  }

  /** Read early so that pressing "Place order" can ask for it at once. */
  private stored: CustomerAddress | null = null;

  private async loadAddress(): Promise<void> {
    try {
      this.stored = await this.orders.address();
    } catch {
      // Checkout still refuses an incomplete address, and then the form opens.
    }
  }

  private askFor(stored: CustomerAddress | null): void {
    this.address.patchValue({
      address: stored?.address ?? '',
      postal_code: stored?.postal_code ?? '',
      city: stored?.city ?? '',
    });
    this.needsAddress.set(true);
  }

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
    // The form appears only when the customer tries to order (PO, December 21).
    if (!this.needsAddress() && this.stored && !this.stored.complete) {
      this.askFor(this.stored);
      return;
    }
    if (this.needsAddress() && this.address.invalid) {
      this.address.markAllAsTouched();
      this.error.set($localize`Complete the address, a 5-digit postal code and the city.`);
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      if (this.needsAddress()) {
        const { address, postal_code, city } = this.address.getRawValue();
        const saved = await this.orders.saveAddress({
          address: address.trim(),
          postal_code: postal_code.trim(),
          city: city.trim(),
        });
        this.stored = saved;
        this.needsAddress.set(!saved.complete);
      }
      const placed = await this.orders.place(
        this.cart.lines().map((line) => ({ product_id: line.product.id, quantity: line.quantity })),
      );
      this.cart.clear();
      await this.router.navigate(['/store/orders', placed.order.id], { state: { placed } });
    } catch (error) {
      const known = error instanceof ApiError ? MESSAGES[error.code] : undefined;
      if (error instanceof ApiError && error.code === 'ADDRESS_REQUIRED') this.askFor(this.stored);
      this.error.set(
        known ?? errorMessage(error, $localize`Could not place the order. Try again.`),
      );
    } finally {
      this.busy.set(false);
    }
  }
}
