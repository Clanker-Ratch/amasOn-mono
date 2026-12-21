import { Component, DestroyRef, OnInit, computed, inject, input, signal } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { formatPrice } from '../../management/shipments/shipments.service';
import { OrderReceipt, PlacedOrder, StoreOrdersService } from './store-orders.service';
import { StoreFooter } from './store-footer';
import { StoreHeader } from './store-header';

export const ORDER_POLL_MS = 5000;

/** The customer follows the same persisted order until the signed notification confirms payment. */
@Component({
  selector: 'app-store-order-receipt',
  imports: [RouterLink, StoreHeader, StoreFooter],
  templateUrl: './order-receipt.html',
  styleUrl: './store.css',
  host: { class: 'brand-store' },
})
export class StoreOrderReceipt implements OnInit {
  readonly id = input.required<string>();
  private readonly orders = inject(StoreOrdersService);
  private readonly auth = inject(AuthService);
  private readonly destroyRef = inject(DestroyRef);
  private readonly initial = inject(Router).currentNavigation()?.extras.state?.['placed'] as
    PlacedOrder | undefined;
  private timer?: ReturnType<typeof setTimeout>;

  protected readonly isCustomer = computed(() => this.auth.user()?.type === 'customer');
  protected readonly order = signal<PlacedOrder | null>(null);
  protected readonly confirmed = signal<OrderReceipt | null>(null);
  protected readonly paymentUrl = signal<string | null>(null);
  protected readonly loading = signal(false);
  protected readonly preparing = signal(false);
  protected readonly statusError = signal<string | null>(null);
  protected readonly paymentError = signal<string | null>(null);
  protected readonly formatPrice = formatPrice;

  protected readonly collected = computed(() => this.confirmed()?.payment_status === 'collected');
  protected readonly paid = computed(
    () => this.collected() && this.confirmed()?.payment_matches_total === true,
  );
  protected readonly refunded = computed(() => this.confirmed()?.payment_status === 'refunded');
  protected readonly accepted = computed(() => {
    const status = this.confirmed()?.order.status;
    return this.paid() && (status === 'in_logistics' || status === 'delivered');
  });
  protected readonly awaitingFulfilment = computed(() => {
    const receipt = this.confirmed();
    return this.paid() && receipt?.shipment === null && receipt.order.status === 'registered';
  });
  protected readonly canPay = computed(() => {
    const receipt = this.confirmed();
    return receipt?.order.status === 'registered' && !this.collected() && !this.refunded();
  });

  constructor() {
    this.destroyRef.onDestroy(() => clearTimeout(this.timer));
  }

  ngOnInit(): void {
    if (!this.isCustomer()) return;
    const id = this.orderId();
    if (this.initial?.order.id === id) this.order.set(this.initial);
    void this.refresh(true);
  }

  /** Refresh never creates another order or treats the browser return as a payment confirmation. */
  protected async refresh(prepare = false): Promise<void> {
    if (this.loading() || this.destroyRef.destroyed) return;
    clearTimeout(this.timer);
    const id = this.orderId();
    if (id === null || !this.isCustomer()) {
      this.statusError.set($localize`:@@storeOrderInvalid:This order could not be found.`);
      return;
    }
    this.loading.set(true);
    this.statusError.set(null);
    try {
      const receipt = await this.orders.receipt(id);
      if (this.destroyRef.destroyed) return;
      const previous = this.confirmed();
      this.order.set(receipt);
      this.confirmed.set(receipt);
      if (
        !this.canPay() ||
        (receipt.payment_status === 'failed' && previous?.payment_status !== 'failed')
      ) {
        this.paymentUrl.set(null);
      }
      if (prepare && this.canPay() && receipt.payment_status !== 'failed') {
        await this.preparePayment();
      }
      // Deferred fulfilment may create the tracking code only after payment.
      if (
        this.canPay() ||
        this.awaitingFulfilment() ||
        (this.accepted() && receipt.shipment === null)
      ) {
        if (!this.destroyRef.destroyed)
          this.timer = setTimeout(() => this.refresh(), ORDER_POLL_MS);
      }
    } catch (error) {
      if (!this.destroyRef.destroyed) {
        this.paymentUrl.set(null);
        this.statusError.set(
          errorMessage(
            error,
            $localize`:@@storeOrderRefreshError:Could not refresh the order. Try again.`,
          ),
        );
      }
    } finally {
      this.loading.set(false);
    }
  }

  protected async preparePayment(): Promise<void> {
    const id = this.orderId();
    if (id === null || !this.canPay() || this.preparing() || this.destroyRef.destroyed) return;
    this.preparing.set(true);
    this.paymentError.set(null);
    try {
      const url = await this.orders.paymentLink(id);
      if (this.destroyRef.destroyed || !this.canPay()) return;
      if (!validPaymentLink(url)) throw new Error('Invalid checkout link');
      this.paymentUrl.set(url);
    } catch (error) {
      if (!this.destroyRef.destroyed) {
        this.paymentError.set(
          errorMessage(
            error,
            $localize`:@@storeOrderPaymentError:Could not open Redsys. Try the payment again.`,
          ),
        );
      }
    } finally {
      this.preparing.set(false);
    }
  }

  private orderId(): number | null {
    const id = Number(this.id());
    return /^\d+$/.test(this.id()) && Number.isInteger(id) && id > 0 && id <= 2_147_483_647
      ? id
      : null;
  }
}

/** The API generates an absolute signed checkout link on its configured origin. */
function validPaymentLink(value: string): boolean {
  try {
    const url = new URL(value);
    const local = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname);
    return (
      (url.protocol === 'https:' || (local && url.protocol === 'http:')) &&
      !url.username &&
      !url.password &&
      url.pathname.startsWith('/api/v1/payments/redsys/checkout/') &&
      !!url.searchParams.get('proof')
    );
  } catch {
    return false;
  }
}
