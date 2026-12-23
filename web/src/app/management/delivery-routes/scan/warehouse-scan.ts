import { Component, ElementRef, inject, signal, viewChild } from '@angular/core';
import { errorMessage } from '../../../api/api-error';
import { STATUS_LABELS } from '../../shipments/shipments.service';
import { DeliveryRoutesService, ScanResult, UnknownQrCodeError } from '../delivery-routes.service';

/**
 * Warehouse scan (RUT-04): a QR scanner that works as a keyboard types the
 * code and Enter into the field. The page shows the proposed vehicle in large
 * type, and the operator accepts it or picks another one.
 */
@Component({
  selector: 'app-warehouse-scan',
  templateUrl: './warehouse-scan.html',
  styleUrl: '../delivery-routes.css',
})
export class WarehouseScan {
  private readonly service = inject(DeliveryRoutesService);

  protected readonly result = signal<ScanResult | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly labels = STATUS_LABELS;

  private readonly codeInput = viewChild.required<ElementRef<HTMLInputElement>>('code');

  protected async scan(code: string): Promise<void> {
    if (!code.trim()) return;
    this.busy.set(true);
    this.error.set(null);
    this.notice.set(null);
    this.result.set(null);
    try {
      this.result.set(await this.service.scan(code));
    } catch (error) {
      this.error.set(
        error instanceof UnknownQrCodeError
          ? error.message
          : errorMessage(error, $localize`Could not read the QR code. Try again.`),
      );
      this.ready();
    } finally {
      this.busy.set(false);
    }
  }

  protected async assign(vehicleId: number | string): Promise<void> {
    const scanned = this.result();
    if (!scanned || vehicleId === '') return;
    this.busy.set(true);
    this.error.set(null);
    try {
      const assignment = await this.service.assign(scanned.shipment.id, Number(vehicleId));
      this.notice.set(
        $localize`${scanned.shipment.tracking_code} goes in ${assignment.vehicle.plate_number}.`,
      );
      this.result.set(null);
      this.ready();
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not assign the vehicle. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected cancel(): void {
    this.result.set(null);
    this.ready();
  }

  /** Empties the field and puts the cursor back, so the next parcel can be scanned at once. */
  private ready(): void {
    const input = this.codeInput().nativeElement;
    input.value = '';
    input.focus();
  }
}
