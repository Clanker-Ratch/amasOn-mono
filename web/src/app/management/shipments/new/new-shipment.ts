import { Component, computed, inject, signal } from '@angular/core';
import { toSignal } from '@angular/core/rxjs-interop';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import {
  PickupPoint,
  PickupPointsService,
} from '../../../public/pickup-points/pickup-points.service';
import { deliveryPoints, followPlaceChoices, placeControls, placesOf } from '../shipment-places';
import {
  Customer,
  CustomersNotAllowedError,
  formatPrice,
  Parcel,
  Rate,
  rateFor,
  ShipmentsService,
  ShipmentType,
} from '../shipments.service';

/**
 * Registers a shipment (WEB-06) and shows its price from the rate while it is
 * filled in. The API works the price out again when it saves it.
 */
@Component({
  selector: 'app-new-shipment',
  imports: [ReactiveFormsModule, RouterLink],
  templateUrl: './new-shipment.html',
  styleUrl: '../shipments.css',
})
export class NewShipmentPage {
  private readonly service = inject(ShipmentsService);
  private readonly router = inject(Router);

  protected readonly form = inject(NonNullableFormBuilder).group({
    customer_id: [0, Validators.min(1)],
    type: ['parcel' as ShipmentType],
    weight_kg: [0, [Validators.required, Validators.min(0.001)]],
    length_cm: [0, [Validators.required, Validators.min(1)]],
    width_cm: [0, [Validators.required, Validators.min(1)]],
    height_cm: [0, [Validators.required, Validators.min(1)]],
    sender_name: ['', [Validators.required, Validators.maxLength(150)]],
    recipient_name: ['', [Validators.required, Validators.maxLength(150)]],
    recipient_phone: ['', [Validators.required, Validators.maxLength(20)]],
    recipient_email: ['', [Validators.email, Validators.maxLength(150)]],
    ...placeControls(),
  });

  protected readonly customers = signal<Customer[] | null>(null);
  protected readonly points = signal<PickupPoint[] | null>(null);
  protected readonly deliveryPoints = deliveryPoints;
  private readonly rates = signal<Rate[]>([]);
  private readonly values = toSignal(this.form.valueChanges, {
    initialValue: this.form.getRawValue(),
  });
  /** The rate the parcel falls into as it is typed, or undefined if none takes it. */
  protected readonly rate = computed(() => rateFor(this.rates(), parcelOf(this.values())));
  protected readonly started = computed(() => (this.values().weight_kg ?? 0) > 0);
  protected readonly formatPrice = formatPrice;
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  constructor() {
    followPlaceChoices(this.form.controls);
    inject(PickupPointsService)
      .active()
      .then(
        (points) => this.points.set(points),
        () => this.error.set($localize`Could not load the pickup points. Reload the page.`),
      );
    Promise.all([this.service.customers(), this.service.rates()]).then(
      ([customers, rates]) => {
        this.customers.set(customers);
        this.rates.set(rates);
      },
      (error: unknown) =>
        this.error.set(
          error instanceof CustomersNotAllowedError
            ? $localize`You cannot see the customer list, so you cannot register shipments yet. Ask an administrator.`
            : errorMessage(error, $localize`Could not load the customers and rates. Try again.`),
        ),
    );
  }

  protected async submit(): Promise<void> {
    const value = this.form.getRawValue();
    if (this.form.invalid) {
      this.form.markAllAsTouched();
      this.error.set($localize`Fill in the fields marked in red.`);
      return;
    }
    if (!this.rate()) {
      this.error.set($localize`No rate takes this weight and size. Check them.`);
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      const created = await this.service.create({
        ...parcelOf(value),
        customer_id: value.customer_id,
        sender_name: value.sender_name,
        recipient_name: value.recipient_name,
        recipient_phone: value.recipient_phone,
        recipient_email: value.recipient_email.trim() || null,
        ...placesOf(this.form.controls, this.points()),
      });
      await this.router.navigate(['/app/shipments', created.id], {
        queryParams: { created: 1 },
      });
    } catch (error) {
      // A 422 explains which field the API refused.
      this.error.set(errorMessage(error, $localize`Could not register the shipment. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}

/** The form takes kilograms, which people know; the API takes grams. */
function parcelOf(
  value: Partial<{ type: ShipmentType; weight_kg: number } & Omit<Parcel, 'type' | 'weight_grams'>>,
): Parcel {
  return {
    type: value.type ?? 'parcel',
    weight_grams: Math.round((value.weight_kg ?? 0) * 1000),
    length_cm: value.length_cm ?? 0,
    width_cm: value.width_cm ?? 0,
    height_cm: value.height_cm ?? 0,
  };
}
