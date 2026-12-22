import { DatePipe } from '@angular/common';
import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { formatPrice } from '../management/shipments/shipments.service';
import { AccountService, CustomerOrder } from './account.service';

const STATUS_LABELS: Readonly<Record<string, string>> = {
  registered: $localize`Registered`,
  in_logistics: $localize`In logistics`,
  in_preparation: $localize`In preparation`,
  prepared: $localize`Prepared`,
  shipped: $localize`Shipped`,
  out_for_delivery: $localize`Out for delivery`,
  delivered: $localize`Delivered`,
  received: $localize`Received`,
  problem: $localize`Problem`,
  cancelled: $localize`Cancelled`,
  returned: $localize`Returned`,
};

/** The customer's orders with their state and receipt, in *My account*. */
@Component({
  selector: 'app-my-orders',
  imports: [DatePipe, RouterLink],
  template: `
    <h2 id="my-orders" i18n>My orders</h2>
    @if (failed()) {
      <p class="error" role="alert" i18n>Could not load your orders. Try again later.</p>
    } @else if (orders(); as orders) {
      @if (orders.length === 0) {
        <p class="card hint" i18n>You have no orders yet.</p>
      } @else {
        <ul aria-labelledby="my-orders">
          @for (order of orders; track order.id) {
            <li class="card">
              <div>
                <strong>{{ order.number }}</strong>
                <span class="badge">{{ label(order.status) }}</span>
                <p class="hint">
                  {{ order.date | date: 'mediumDate' }} · {{ formatPrice(order.total_cents) }}
                </p>
              </div>
              <div class="actions">
                <!-- Phone and email orders are billed: their receipt is the invoice. -->
                @if (order.channel === 'web') {
                  <a class="button secondary back" [routerLink]="['/store/orders', order.id]" i18n
                    >Receipt</a
                  >
                }
                @if (order.tracking_code; as code) {
                  <!-- The tracking page is static, outside this application. -->
                  <a class="button secondary back" [href]="trackingUrl(code)" i18n>Track</a>
                }
              </div>
            </li>
          }
        </ul>
      }
    } @else {
      <p class="hint" i18n>Loading your orders…</p>
    }
  `,
  styleUrl: './account-list.css',
})
export class MyOrders {
  protected readonly orders = signal<CustomerOrder[] | null>(null);
  protected readonly failed = signal(false);
  protected readonly formatPrice = formatPrice;

  constructor() {
    inject(AccountService)
      .orders()
      .then(
        (orders) => this.orders.set(orders),
        () => this.failed.set(true),
      );
  }

  protected label(status: string): string {
    return STATUS_LABELS[status] ?? status;
  }

  /** Relative to the base address, so it keeps the language of the page. */
  protected trackingUrl(code: string): string {
    return `track/?code=${encodeURIComponent(code)}`;
  }
}
