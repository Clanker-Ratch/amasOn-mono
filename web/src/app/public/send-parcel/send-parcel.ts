import { StoreHeader } from '../store/store-header';
import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router } from '@angular/router';
import { ApiError, errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { formatPrice, ShipmentType } from '../../management/shipments/shipments.service';
import { PickupPoint, PickupPointsService } from '../pickup-points/pickup-points.service';
import { PrepaidParcel, PrepaidShipmentsService, Quote } from './prepaid-shipments.service';

/**
 * "Send a parcel" (PUB-08): parcel details, quote, then sender, recipient and
 * pickup point, and the Redsys prepayment. Sending a parcel needs a customer
 * account (PO, December 17); the API checks it again on every request.
 */
@Component({
  selector: 'app-send-parcel',
  imports: [ReactiveFormsModule, StoreHeader],
  templateUrl: './send-parcel.html',
  styleUrl: './send-parcel.css',
  host: { class: 'brand-store' },
})
export class SendParcel {
  private readonly shipments = inject(PrepaidShipmentsService);
  private readonly router = inject(Router);
  private readonly fb = inject(NonNullableFormBuilder);
  private readonly auth = inject(AuthService);

  protected readonly isCustomer = computed(() => this.auth.user()?.type === 'customer');

  protected readonly parcel = this.fb.group({
    type: ['parcel' as ShipmentType],
    weight_kg: [0, [Validators.required, Validators.min(0.001)]],
    length_cm: [0, [Validators.required, Validators.min(1)]],
    width_cm: [0, [Validators.required, Validators.min(1)]],
    height_cm: [0, [Validators.required, Validators.min(1)]],
  });

  // Limits of the shipment table, which the API checks again.
  protected readonly details = this.fb.group({
    sender_name: ['', [Validators.required, Validators.maxLength(150)]],
    sender_address: ['', [Validators.required, Validators.maxLength(200)]],
    recipient_name: ['', [Validators.required, Validators.maxLength(150)]],
    recipient_phone: ['', Validators.maxLength(20)],
    recipient_email: ['', [Validators.email, Validators.maxLength(150)]],
    recipient_address: ['', [Validators.required, Validators.maxLength(200)]],
    recipient_postal_code: ['', [Validators.required, Validators.pattern(/^\d{5}$/)]],
    recipient_city: ['', [Validators.required, Validators.maxLength(80)]],
    pickup_point_id: [0, Validators.min(1)],
  });

  /** The quote of the parcel as it is now; cleared when the parcel changes. */
  protected readonly quote = signal<Quote | null>(null);
  protected readonly points = signal<PickupPoint[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly formatPrice = formatPrice;
  protected readonly noHours = $localize`Opening hours not available`;

  constructor() {
    // A price only holds for the parcel it was calculated for.
    this.parcel.valueChanges.subscribe(() => this.quote.set(null));
    inject(PickupPointsService)
      .active()
      .then(
        (points) => this.points.set(points),
        () => this.error.set($localize`Could not load the pickup points. Reload the page.`),
      );
  }

  protected async calculate(): Promise<void> {
    if (this.parcel.invalid) {
      this.parcel.markAllAsTouched();
      this.error.set($localize`Enter the weight and the size of the parcel.`);
      return;
    }
    await this.run(async () => this.quote.set(await this.shipments.quote(this.parcelValue())), {
      NO_APPLICABLE_RATE: $localize`We do not take a parcel of this weight and size. Check them.`,
    });
  }

  protected async pay(): Promise<void> {
    if (this.details.invalid) {
      this.details.markAllAsTouched();
      this.error.set($localize`Fill in the fields marked in red and pick a pickup point.`);
      return;
    }
    const details = this.details.getRawValue();
    await this.run(async () => {
      const prepayment = await this.shipments.prepay({
        ...this.parcelValue(),
        ...details,
        recipient_phone: details.recipient_phone.trim() || null,
        recipient_email: details.recipient_email.trim() || null,
      });
      // The receipt page shows the Redsys link and waits for the payment.
      await this.router.navigate(['/send', prepayment.tracking_code], {
        state: { paymentUrl: prepayment.payment_url },
      });
    });
  }

  private parcelValue(): PrepaidParcel {
    const value = this.parcel.getRawValue();
    return {
      type: value.type,
      weight_grams: Math.round(value.weight_kg * 1000),
      length_cm: value.length_cm,
      width_cm: value.width_cm,
      height_cm: value.height_cm,
    };
  }

  /** Runs one request with the busy flag, and shows its error in our words when we have them. */
  private async run(work: () => Promise<void>, messages: Record<string, string> = {}) {
    this.busy.set(true);
    this.error.set(null);
    try {
      await work();
    } catch (error) {
      const known = error instanceof ApiError ? messages[error.code] : undefined;
      this.error.set(known ?? errorMessage(error, $localize`Something went wrong. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
