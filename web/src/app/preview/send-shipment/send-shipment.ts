import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { toSignal } from '@angular/core/rxjs-interop';
import { CurrencyPipe } from '@angular/common';
import { RouterLink } from '@angular/router';
import { SAMPLE_RATES, Shipment, ShipmentStore, ShipmentType, quote } from '../shipment-store';

@Component({
  selector: 'app-send-shipment',
  imports: [ReactiveFormsModule, CurrencyPipe, RouterLink],
  templateUrl: './send-shipment.html',
})
export class SendShipment {
  private readonly store = inject(ShipmentStore);

  protected readonly rates = SAMPLE_RATES;
  protected readonly form = inject(NonNullableFormBuilder).group({
    senderName: ['', Validators.required],
    senderAddress: ['', Validators.required],
    recipientName: ['', Validators.required],
    recipientAddress: ['', Validators.required],
    type: ['parcel' as ShipmentType, Validators.required],
    weightKg: [1, [Validators.required, Validators.min(0.01)]],
  });

  private readonly value = toSignal(this.form.valueChanges, {
    initialValue: this.form.getRawValue(),
  });

  protected readonly rate = computed(() => {
    const { type, weightKg } = this.value();
    return type && weightKg ? quote(type, Number(weightKg)) : undefined;
  });

  protected readonly created = signal<Shipment | undefined>(undefined);

  protected submit(): void {
    if (this.form.invalid || !this.rate()) {
      this.form.markAllAsTouched();
      return;
    }
    const value = this.form.getRawValue();
    this.created.set(
      this.store.create({
        type: value.type,
        weightKg: Number(value.weightKg),
        sender: { name: value.senderName.trim(), address: value.senderAddress.trim() },
        recipient: { name: value.recipientName.trim(), address: value.recipientAddress.trim() },
      }),
    );
  }

  protected sendAnother(): void {
    this.created.set(undefined);
    this.form.reset();
  }
}
