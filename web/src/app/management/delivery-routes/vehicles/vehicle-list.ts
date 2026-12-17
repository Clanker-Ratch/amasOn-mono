import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../../api/api-error';
import { DeliveryRoutesService, VEHICLE_STATUS_LABELS, Vehicle } from '../delivery-routes.service';

/**
 * The fleet as a simple list: each vehicle is available for routes or not
 * (RUT-04), and the manager switches it between the two (FLT-05).
 */
@Component({
  selector: 'app-vehicle-list',
  templateUrl: './vehicle-list.html',
  styleUrl: '../delivery-routes.css',
})
export class VehicleList {
  private readonly service = inject(DeliveryRoutesService);
  protected readonly vehicles = signal<Vehicle[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly labels = VEHICLE_STATUS_LABELS;

  constructor() {
    this.service.vehicles().then(
      (vehicles) =>
        this.vehicles.set(
          [...vehicles].sort((a, b) => a.plate_number.localeCompare(b.plate_number)),
        ),
      (error) => this.error.set(errorMessage(error, 'Could not load the vehicles. Try again.')),
    );
  }

  protected async setAvailable(vehicle: Vehicle, available: boolean): Promise<void> {
    this.busy.set(true);
    this.notice.set(null);
    this.error.set(null);
    try {
      const changed = await this.service.setAvailable(vehicle.id, available);
      this.vehicles.update((list) =>
        list!.map((candidate) =>
          candidate.id === vehicle.id ? { ...candidate, ...changed } : candidate,
        ),
      );
      this.notice.set(
        `${vehicle.plate_number} is ${available ? 'available for routes' : 'out of routes'}.`,
      );
    } catch (error) {
      this.error.set(errorMessage(error, `Could not change ${vehicle.plate_number}. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
