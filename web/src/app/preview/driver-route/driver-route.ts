import { Component, inject } from '@angular/core';
import {
  DRIVER_STATUSES,
  SAMPLE_LOCATIONS,
  STATUS_LABELS,
  ShipmentStatus,
  ShipmentStore,
  currentStatus,
} from '../shipment-store';

@Component({
  selector: 'app-driver-route',
  templateUrl: './driver-route.html',
})
export class DriverRoute {
  private readonly store = inject(ShipmentStore);

  protected readonly stops = this.store.driverRoute;
  protected readonly statuses = DRIVER_STATUSES;
  protected readonly locations = SAMPLE_LOCATIONS;
  protected readonly labels = STATUS_LABELS;
  protected readonly currentStatus = currentStatus;

  protected update(trackingCode: string, status: string, location: string): void {
    this.store.updateStatus(trackingCode, status as ShipmentStatus, location);
  }
}
