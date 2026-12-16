import { Component, computed, inject, input, linkedSignal } from '@angular/core';
import { DatePipe } from '@angular/common';
import { Router } from '@angular/router';
import { STATUS_LABELS, ShipmentStore, currentStatus } from '../shipment-store';

@Component({
  selector: 'app-track-shipment',
  imports: [DatePipe],
  templateUrl: './track-shipment.html',
})
export class TrackShipment {
  private readonly store = inject(ShipmentStore);
  private readonly router = inject(Router);

  /** Tracking code from the `code` query parameter, so a result can be shared as a link. */
  readonly code = input<string | undefined>();

  protected readonly query = linkedSignal(() => this.code() ?? '');
  protected readonly labels = STATUS_LABELS;
  protected readonly shipment = computed(() => {
    const code = this.code();
    return code ? this.store.find(code) : undefined;
  });
  protected readonly status = computed(() => {
    const shipment = this.shipment();
    return shipment ? currentStatus(shipment) : undefined;
  });

  protected search(event: Event): void {
    event.preventDefault();
    const code = this.query().trim().toUpperCase();
    this.router.navigate([], { queryParams: { code: code || null } });
  }
}
