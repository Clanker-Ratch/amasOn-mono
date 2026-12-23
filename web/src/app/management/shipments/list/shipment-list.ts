import { Component, effect, inject, input, signal } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { AuthService } from '../../../auth/auth.service';
import { formatSentAt } from '../../mail/mail.service';
import {
  CREATE_SHIPMENTS_PERMISSION,
  FILTER_LABELS,
  ShipmentFilter,
  ShipmentsService,
  ShipmentSummary,
  STATUS_LABELS,
} from '../shipments.service';
import { StackedTable } from '../../stacked-table/stacked-table';

/** Shipments, newest first, filtered by status (WEB-06) or awaiting drop-off (ENV-06). */
@Component({
  selector: 'app-shipment-list',
  imports: [RouterLink, StackedTable],
  templateUrl: './shipment-list.html',
  styleUrl: '../shipments.css',
})
export class ShipmentList {
  private readonly service = inject(ShipmentsService);
  private readonly router = inject(Router);

  /** From the `status` query parameter, so a filtered list can be reloaded or shared. */
  readonly status = input<string | undefined>();

  protected readonly filters = Object.entries(FILTER_LABELS) as [ShipmentFilter, string][];
  protected readonly labels = STATUS_LABELS;
  protected readonly shipments = signal<ShipmentSummary[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly canCreate = inject(AuthService).hasPermission(CREATE_SHIPMENTS_PERMISSION);
  protected readonly formatDate = formatSentAt;

  constructor() {
    effect(() => {
      const status = this.status();
      // An unknown status in the URL shows every shipment instead of none.
      const filter = status && status in FILTER_LABELS ? (status as ShipmentFilter) : undefined;
      this.shipments.set(null);
      this.service.list(filter).then(
        (shipments) => this.shipments.set(shipments),
        () => this.error.set($localize`Could not load the shipments. Try again.`),
      );
    });
  }

  protected filter(status: string): void {
    void this.router.navigate([], { queryParams: { status: status || null } });
  }
}
