import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../../api/api-error';
import { AuthService } from '../../../auth/auth.service';
import { VEHICLES, vehicleForm, vehicleTypeLabel } from '../../master-data/kinds';
import { MasterDataForm } from '../../master-data/master-data-form';
import { MasterDataService, MasterRecord } from '../../master-data/master-data.service';
import { DeliveryRoutesService, VEHICLE_STATUS_LABELS, Vehicle } from '../delivery-routes.service';
import { StackedTable } from '../../stacked-table/stacked-table';

/**
 * The fleet as a simple list: each vehicle is available for routes or not
 * (RUT-04), and the manager switches it between the two (FLT-05). With
 * `fleet.manage`, vehicles are also created and edited here (WEB-05).
 */
@Component({
  selector: 'app-vehicle-list',
  imports: [MasterDataForm, StackedTable],
  templateUrl: './vehicle-list.html',
  styleUrl: '../delivery-routes.css',
})
export class VehicleList {
  private readonly service = inject(DeliveryRoutesService);
  private readonly masterData = inject(MasterDataService);
  private readonly auth = inject(AuthService);
  protected readonly vehicles = signal<Vehicle[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly labels = VEHICLE_STATUS_LABELS;
  protected readonly typeLabel = vehicleTypeLabel;
  /** Every base, the removed ones too: a retired vehicle may still have one. */
  protected readonly bases = signal<readonly MasterRecord[] | null>(null);
  protected readonly canManage = computed(() => this.auth.hasPermission(VEHICLES.permission));
  /** The vehicle in the form: null when closed, `{ record: null }` for a new one. */
  protected readonly editing = signal<{ record: MasterRecord | null } | null>(null);
  protected readonly form = computed(() =>
    vehicleForm(this.bases() ?? [], this.editing()?.record ?? null),
  );

  constructor() {
    this.load();
    this.loadBases();
  }

  protected openNew(): void {
    this.notice.set(null);
    this.editing.set({ record: null });
  }

  protected openEdit(vehicle: Vehicle): void {
    this.notice.set(null);
    // The API answers with every field of the vehicle, the volume included.
    this.editing.set({ record: { ...vehicle, active: true } });
  }

  protected close(): void {
    this.editing.set(null);
  }

  protected onSaved(message: string): void {
    this.editing.set(null);
    this.notice.set(message);
    this.load();
  }

  protected baseName(vehicle: Vehicle): string {
    const base = this.bases()?.find((candidate) => candidate.id === vehicle.warehouse_id);
    return base ? String(base['name']) : '—';
  }

  private loadBases(): void {
    this.masterData.list('warehouses', { includeInactive: true }).then(
      (bases) => this.bases.set(bases),
      (error) =>
        this.error.set(errorMessage(error, $localize`Could not load the bases. Try again.`)),
    );
  }

  private load(): void {
    this.service.vehicles().then(
      (vehicles) =>
        this.vehicles.set(
          [...vehicles].sort((a, b) => a.plate_number.localeCompare(b.plate_number)),
        ),
      (error) =>
        this.error.set(errorMessage(error, $localize`Could not load the vehicles. Try again.`)),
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
        available
          ? $localize`${vehicle.plate_number} is available for routes.`
          : $localize`${vehicle.plate_number} is out of routes.`,
      );
    } catch (error) {
      this.error.set(
        errorMessage(error, $localize`Could not change ${vehicle.plate_number}. Try again.`),
      );
    } finally {
      this.busy.set(false);
    }
  }
}
