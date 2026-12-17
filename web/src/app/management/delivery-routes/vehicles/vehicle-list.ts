import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../../api/api-error';
import { DeliveryRoutesService, VEHICLE_STATUS_LABELS, Vehicle } from '../delivery-routes.service';

/** The fleet as a simple list: each vehicle is available for routes or not (RUT-04). */
@Component({
  selector: 'app-vehicle-list',
  templateUrl: './vehicle-list.html',
  styleUrl: '../delivery-routes.css',
})
export class VehicleList {
  protected readonly vehicles = signal<Vehicle[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly labels = VEHICLE_STATUS_LABELS;

  constructor() {
    inject(DeliveryRoutesService)
      .vehicles()
      .then(
        (vehicles) =>
          this.vehicles.set(
            [...vehicles].sort((a, b) => a.plate_number.localeCompare(b.plate_number)),
          ),
        (error) => this.error.set(errorMessage(error, 'Could not load the vehicles. Try again.')),
      );
  }
}
