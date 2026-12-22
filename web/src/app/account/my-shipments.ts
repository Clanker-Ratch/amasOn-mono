import { DatePipe } from '@angular/common';
import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import {
  CustomerShipment,
  PrepaidShipmentsService,
} from '../public/send-parcel/prepaid-shipments.service';

const STATUS_LABELS: Readonly<Record<string, string>> = {
  registered: $localize`Registered`,
  awaiting_drop_off: $localize`Waiting for you to drop it off`,
  paid: $localize`Paid`,
  in_warehouse: $localize`In the warehouse`,
  assigned: $localize`Driver assigned`,
  out_for_delivery: $localize`Out for delivery`,
  at_pickup_point: $localize`At the pickup point`,
  delivered: $localize`Delivered`,
  cancelled: $localize`Cancelled`,
  incident: $localize`Delivery incident`,
};

/** The customer's own shipments, in *My account*. */
@Component({
  selector: 'app-my-shipments',
  imports: [DatePipe, RouterLink],
  template: `
    <h2 id="my-shipments" i18n>My shipments</h2>
    @if (failed()) {
      <p class="error" role="alert" i18n>Could not load your shipments. Try again later.</p>
    } @else if (shipments(); as shipments) {
      @if (shipments.length === 0) {
        <p class="card hint" i18n>You have no shipments yet.</p>
      } @else {
        <ul aria-labelledby="my-shipments">
          @for (shipment of shipments; track shipment.tracking_code) {
            <li class="card">
              <div>
                <strong>{{ shipment.tracking_code }}</strong>
                <span class="badge" [class]="shipment.status">{{ label(shipment.status) }}</span>
                <p class="hint">
                  {{ shipment.recipient_name }}, {{ shipment.recipient_city }} ·
                  {{ shipment.created_at | date: 'mediumDate' }}
                </p>
              </div>
              <div class="actions">
                @if (shipment.prepaid) {
                  <a
                    class="button secondary back"
                    [routerLink]="['/send', shipment.tracking_code]"
                    i18n
                    >Receipt</a
                  >
                }
                <!-- The tracking page is static, outside this application. -->
                <a class="button secondary back" [href]="trackingUrl(shipment)" i18n>Track</a>
              </div>
            </li>
          }
        </ul>
      }
    } @else {
      <p class="hint" i18n>Loading your shipments…</p>
    }
  `,
  styles: `
    h2 {
      margin: 1.75rem 0 0.75rem;
      color: var(--brand-dark);
    }
    ul {
      display: grid;
      gap: 0.75rem;
      margin: 0;
      padding: 0;
      list-style: none;
    }
    li {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 0.75rem;
      margin: 0;
    }
    .badge {
      display: inline-block;
      margin-left: 0.5rem;
    }
    p {
      margin: 0.35rem 0 0;
    }
  `,
})
export class MyShipments {
  protected readonly shipments = signal<CustomerShipment[] | null>(null);
  protected readonly failed = signal(false);

  constructor() {
    inject(PrepaidShipmentsService)
      .mine()
      .then(
        (shipments) => this.shipments.set(shipments),
        () => this.failed.set(true),
      );
  }

  protected label(status: string): string {
    return STATUS_LABELS[status] ?? status;
  }

  /** Relative to the base address, so it keeps the language of the page. */
  protected trackingUrl(shipment: CustomerShipment): string {
    return `track/?code=${encodeURIComponent(shipment.tracking_code)}`;
  }
}
