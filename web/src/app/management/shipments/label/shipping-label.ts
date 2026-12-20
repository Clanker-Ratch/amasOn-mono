import { Component, inject, input, numberAttribute, OnInit, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import QRCode from 'qrcode';
import { Shipment, ShipmentsService } from '../shipments.service';

/**
 * The printable label of a shipment (WEB-06): its QR code, which the
 * warehouse scanners read, the tracking code and the addresses. Printing
 * leaves out the menu and the buttons (`styles.css`).
 */
@Component({
  selector: 'app-shipping-label',
  imports: [RouterLink],
  templateUrl: './shipping-label.html',
  styleUrl: '../shipments.css',
})
export class ShippingLabel implements OnInit {
  protected readonly aria = {
    qr: (code: string) => $localize`QR code ${code}`,
  };

  private readonly service = inject(ShipmentsService);

  readonly id = input.required({ transform: numberAttribute });

  protected readonly shipment = signal<Shipment | null>(null);
  /** The QR code as an SVG image, which prints sharp at any size. */
  protected readonly qr = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);

  async ngOnInit(): Promise<void> {
    try {
      const shipment = await this.service.shipment(this.id());
      const svg = await QRCode.toString(shipment.qr_code, { type: 'svg', margin: 1 });
      this.qr.set(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`);
      this.shipment.set(shipment);
    } catch {
      this.error.set($localize`Could not prepare the label. Try again.`);
    }
  }

  protected print(): void {
    window.print();
  }
}
