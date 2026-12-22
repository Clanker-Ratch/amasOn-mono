import { StoreHeader } from '../store/store-header';
import { Component, DestroyRef, OnInit, inject, input, signal } from '@angular/core';
import { Router } from '@angular/router';
import QRCode from 'qrcode';
import { errorMessage } from '../../api/api-error';
import { formatPrice } from '../../management/shipments/shipments.service';
import { PrepaidShipmentsService, Receipt } from './prepaid-shipments.service';

/** How often the page asks again while Redsys has not confirmed the payment. */
export const RECEIPT_POLL_MS = 5000;

/**
 * Receipt of a prepaid shipment (PUB-08), with the code to take to the
 * pickup point. Redsys confirms the payment to the API, not to this page, so
 * the page asks for the receipt until the payment is confirmed.
 */
@Component({
  selector: 'app-parcel-receipt',
  imports: [StoreHeader],
  templateUrl: './parcel-receipt.html',
  styleUrl: './send-parcel.css',
  host: { class: 'brand-store' },
})
export class ParcelReceipt implements OnInit {
  private readonly shipments = inject(PrepaidShipmentsService);

  /** The tracking code, from the route. */
  readonly code = input.required<string>();

  /** The Redsys page, only right after the prepayment (navigation state). */
  protected readonly paymentUrl: string | null = paymentUrlFrom(
    inject(Router).currentNavigation()?.extras.state,
  );
  protected readonly receipt = signal<Receipt | null>(null);
  protected readonly qr = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly formatPrice = formatPrice;

  private timer?: ReturnType<typeof setTimeout>;
  private stopped = false;

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      this.stopped = true;
      clearTimeout(this.timer);
    });
  }

  ngOnInit(): void {
    void this.check();
  }

  protected print(): void {
    window.print();
  }

  private async check(): Promise<void> {
    if (this.stopped) return;
    try {
      const receipt = await this.shipments.receipt(this.code());
      if (this.stopped) return;
      if (!receipt) {
        this.timer = setTimeout(() => this.check(), RECEIPT_POLL_MS);
        return;
      }
      const svg = await QRCode.toString(receipt.drop_off_code, { type: 'svg', margin: 1 });
      this.qr.set(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`);
      this.receipt.set(receipt);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the receipt. Reload the page.`));
    }
  }
}

/** Only an http(s) address is used as the payment link. */
function paymentUrlFrom(state: unknown): string | null {
  const url = (state as { paymentUrl?: unknown } | undefined)?.paymentUrl;
  return typeof url === 'string' && /^https?:\/\//.test(url) ? url : null;
}
