import { Component, computed, inject, input, numberAttribute, OnInit, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import { formatSentAt } from '../../mail/mail.service';
import {
  FILTER_LABELS,
  formatPrice,
  isAwaitingDropOff,
  ManualStatus,
  manualStatuses,
  PAYMENT_STATUS_LABELS,
  Shipment,
  ShipmentNotFoundError,
  ShipmentsService,
  STATUS_LABELS,
} from '../shipments.service';

const ACTION_LABELS: Readonly<Record<ManualStatus, string>> = {
  paid: $localize`Mark as paid`,
  in_warehouse: $localize`Receive in the warehouse`,
  incident: $localize`Flag an incident`,
  cancelled: $localize`Cancel shipment`,
};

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
  protected readonly actionLabels = ACTION_LABELS;
  protected readonly actions = computed(() => {
    const shipment = this.shipment();
    return shipment ? manualStatuses(shipment) : [];
  });
  /** The change waiting for a second click: it cannot be undone. */
  protected readonly confirming = signal<ManualStatus | null>(null);
  protected readonly busy = signal(false);
  protected readonly changeError = signal<string | null>(null);

  ngOnInit(): void {
    this.service.shipment(this.id()).then(
      (shipment) => this.shipment.set(shipment),
      (error) =>
        this.error.set(
          error instanceof ShipmentNotFoundError
            ? error.message
            : errorMessage(error, $localize`Could not load the shipment. Try again.`),
        ),
    );
  }

  /** An incident and a cancellation have no way back, so they ask first. */
  protected choose(status: ManualStatus): void {
    this.changeError.set(null);
    if (status === 'incident' || status === 'cancelled') this.confirming.set(status);
    else void this.change(status);
  }

  protected async change(status: ManualStatus, comment = ''): Promise<void> {
    this.busy.set(true);
    this.changeError.set(null);
    try {
      this.shipment.set(
        await this.service.changeStatus(this.id(), status, comment.trim() || undefined),
      );
      this.confirming.set(null);
    } catch (error) {
      this.changeError.set(errorMessage(error, $localize`Could not change the status. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
