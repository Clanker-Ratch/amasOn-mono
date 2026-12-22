import { DestroyRef, inject } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { AbstractControl, FormControl, Validators } from '@angular/forms';
import { startWith } from 'rxjs';
import { PickupPoint } from '../../public/pickup-points/pickup-points.service';

/** Where a shipment starts and ends, as `POST /shipments` and `/shipments/prepaid` take it. */
export interface ShipmentPlaces {
  readonly sender_address: string;
  readonly sender_postal_code: string;
  readonly sender_city: string;
  /** Excludes a drop-off point. */
  readonly collect_at_sender: boolean;
  readonly drop_off_point_id: number | null;
  /** Null when the parcel goes to the recipient address. */
  readonly delivery_point_id: number | null;
  readonly recipient_address: string;
  readonly recipient_postal_code: string;
  readonly recipient_city: string;
}

type PlaceChoice = 'address' | 'point';

/** Controls shared by "Send a parcel" and the management form; limits of the shipment table. */
export function placeControls() {
  const text = (max: number) =>
    new FormControl('', {
      nonNullable: true,
      validators: [Validators.required, Validators.maxLength(max)],
    });
  const postalCode = () =>
    new FormControl('', {
      nonNullable: true,
      validators: [Validators.required, Validators.pattern(/^\d{5}$/)],
    });
  const choice = () => new FormControl<PlaceChoice>('address', { nonNullable: true });
  const point = () => new FormControl(0, { nonNullable: true, validators: Validators.min(1) });
  return {
    sender_address: text(200),
    sender_postal_code: postalCode(),
    sender_city: text(80),
    collection: choice(),
    drop_off_point_id: point(),
    delivery: choice(),
    delivery_point_id: point(),
    recipient_address: text(200),
    recipient_postal_code: postalCode(),
    recipient_city: text(80),
  };
}

type PlaceControls = ReturnType<typeof placeControls>;

/**
 * Disables the fields the choices leave out, so they do not make the form
 * invalid, and keeps the two points different. Call it in a constructor.
 */
export function followPlaceChoices(controls: PlaceControls): void {
  const destroyRef = inject(DestroyRef);
  const enable = (control: AbstractControl, enabled: boolean) =>
    enabled ? control.enable() : control.disable();
  const follow = <T>(control: FormControl<T>, change: (value: T) => void) =>
    control.valueChanges
      .pipe(startWith(control.value), takeUntilDestroyed(destroyRef))
      .subscribe(change);

  follow(controls.collection, (collection) => {
    enable(controls.drop_off_point_id, collection === 'point');
    // A forgotten drop-off point would stay hidden from the delivery points.
    if (collection === 'address') controls.drop_off_point_id.reset();
  });
  follow(controls.delivery, (delivery) => {
    enable(controls.delivery_point_id, delivery === 'point');
    enable(controls.recipient_address, delivery === 'address');
    enable(controls.recipient_postal_code, delivery === 'address');
    enable(controls.recipient_city, delivery === 'address');
  });
  follow(controls.drop_off_point_id, (id) => {
    if (id && id === controls.delivery_point_id.value) controls.delivery_point_id.reset();
  });
}

/** The points the parcel can be delivered to: all but the one where it is dropped off. */
export function deliveryPoints(
  points: readonly PickupPoint[],
  controls: PlaceControls,
): PickupPoint[] {
  return points.filter((point) => point.id !== controls.drop_off_point_id.value);
}

/** The request fields of the choices. Only for a valid form. */
export function placesOf(
  controls: PlaceControls,
  points: readonly PickupPoint[] | null,
): ShipmentPlaces {
  const deliveryPoint =
    controls.delivery.value === 'point'
      ? points?.find((point) => point.id === controls.delivery_point_id.value)
      : undefined;
  const collect = controls.collection.value === 'address';
  return {
    sender_address: controls.sender_address.value,
    sender_postal_code: controls.sender_postal_code.value,
    sender_city: controls.sender_city.value,
    collect_at_sender: collect,
    drop_off_point_id: collect ? null : controls.drop_off_point_id.value,
    delivery_point_id: deliveryPoint?.id ?? null,
    // The API needs a recipient address in every shipment: the point's own one.
    recipient_address: deliveryPoint?.address ?? controls.recipient_address.value,
    recipient_postal_code: deliveryPoint?.postal_code ?? controls.recipient_postal_code.value,
    recipient_city: deliveryPoint?.city ?? controls.recipient_city.value,
  };
}
