import { Component, inject, input, numberAttribute, OnInit, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import { formatSentAt } from '../../mail/mail.service';
import {
  FILTER_LABELS,
  formatPrice,
  isAwaitingDropOff,
  PAYMENT_STATUS_LABELS,
  Shipment,
  ShipmentNotFoundError,
  ShipmentsService,
  STATUS_LABELS,
} from '../shipments.service';

/** One shipment with its full status history (WEB-06). */
@Component({
  selector: 'app-shipment-detail',
  imports: [RouterLink],
  templateUrl: './shipment-detail.html',
  styleUrl: '../shipments.css',
})
export class ShipmentDetail implements OnInit {
  private readonly service = inject(ShipmentsService);

  readonly id = input.required({ transform: numberAttribute });
  /** Set by the new shipment page after registering it. */
  readonly created = input<string | undefined>();

  protected readonly shipment = signal<Shipment | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly labels = STATUS_LABELS;
  protected readonly awaitingLabel = FILTER_LABELS.awaiting_drop_off;
  protected readonly paymentLabels = PAYMENT_STATUS_LABELS;
  protected readonly isAwaitingDropOff = isAwaitingDropOff;
  protected readonly formatDate = formatSentAt;
  protected readonly formatPrice = formatPrice;

  ngOnInit(): void {
    this.service.shipment(this.id()).then(
      (shipment) => this.shipment.set(shipment),
      (error) =>
        this.error.set(
          error instanceof ShipmentNotFoundError
            ? error.message
            : errorMessage(error, 'Could not load the shipment. Try again.'),
        ),
    );
  }
}
