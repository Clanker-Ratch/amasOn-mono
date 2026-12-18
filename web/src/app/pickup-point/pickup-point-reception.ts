import { Component, inject, input, signal } from '@angular/core';
import { FormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import QRCode from 'qrcode';
import { errorMessage } from '../api/api-error';
import { QrScanner } from '../driver/qr-scanner/qr-scanner';
import { formatPrice } from '../management/shipments/shipments.service';
import {
  ParcelReceived,
  PickupPointService,
  ReceptionDecision,
  ReceptionMeasurements,
  ReceptionPriceChanged,
} from './pickup-point.service';

@Component({
  selector: 'app-pickup-point-reception',
  imports: [ReactiveFormsModule, QrScanner],
  templateUrl: './pickup-point-reception.html',
  styleUrl: './pickup-point-reception.css',
})
export class PickupPointReception {
  readonly active = input(false);

  private readonly point = inject(PickupPointService);
  private readonly fb = inject(FormBuilder).nonNullable;

  protected readonly form = this.fb.group({
    drop_off_code: ['', [Validators.required, Validators.maxLength(64)]],
    weight_grams: [0, [Validators.required, Validators.min(1), Validators.max(2_147_483_647)]],
    length_cm: [0, [Validators.required, Validators.min(1), Validators.max(32_767)]],
    width_cm: [0, [Validators.required, Validators.min(1), Validators.max(32_767)]],
    height_cm: [0, [Validators.required, Validators.min(1), Validators.max(32_767)]],
  });
  protected readonly formatPrice = formatPrice;
  protected readonly scanning = signal(false);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly changed = signal<{
    measurements: ReceptionMeasurements;
    quote: ReceptionPriceChanged;
  } | null>(null);
  protected readonly declined = signal<string | null>(null);
  protected readonly received = signal<ParcelReceived | null>(null);
  protected readonly qr = signal<string | null>(null);
  protected readonly closeCamera = $localize`Close camera`;
  protected readonly scanDropOff = $localize`Scan drop-off code`;

  protected onScanned(code: string): void {
    this.form.controls.drop_off_code.setValue(code.trim());
    this.scanning.set(false);
  }

  protected async check(): Promise<void> {
    this.form.markAllAsTouched();
    const raw = this.form.getRawValue();
    const { drop_off_code, ...dimensions } = raw;
    const code = drop_off_code.trim();
    if (this.form.invalid || !code || !Object.values(dimensions).every(Number.isInteger)) {
      this.error.set(
        $localize`Enter the drop-off code, weight in whole grams and dimensions in whole centimetres.`,
      );
      return;
    }
    await this.receive({ drop_off_code: code, ...dimensions });
  }

  protected async decide(agrees: boolean): Promise<void> {
    const pending = this.changed();
    if (!pending) return;
    const decision: ReceptionDecision = agrees
      ? { customer_agrees: true, accepted_price_cents: pending.quote.real_cents }
      : { customer_agrees: false };
    await this.receive(pending.measurements, decision);
  }

  protected reset(): void {
    this.form.reset();
    this.changed.set(null);
    this.declined.set(null);
    this.received.set(null);
    this.qr.set(null);
    this.error.set(null);
  }

  protected async prepareLabel(receipt: ParcelReceived): Promise<void> {
    try {
      const svg = await QRCode.toString(receipt.label.qr_code, { type: 'svg', margin: 1 });
      if (this.received() === receipt) {
        this.qr.set(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`);
        this.error.set(null);
      }
    } catch {
      if (this.received() === receipt)
        this.error.set($localize`The parcel was received, but the label QR could not be prepared.`);
    }
  }

  protected print(): void {
    window.print();
  }

  private async receive(
    measurements: ReceptionMeasurements,
    decision?: ReceptionDecision,
  ): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true);
    this.scanning.set(false);
    this.error.set(null);
    try {
      const result = await this.point.receive(measurements, decision);
      if (result.result === 'price_changed') {
        this.changed.set({ measurements, quote: result });
      } else {
        this.changed.set(null);
        if (result.result === 'declined') {
          this.declined.set(result.tracking_code);
        } else {
          this.received.set(result);
          await this.prepareLabel(result);
        }
      }
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not receive the parcel. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
