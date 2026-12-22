import { Component, ElementRef, afterRenderEffect, inject, signal, viewChild } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { errorMessage, hasStatus } from '../api/api-error';
import { AuthService } from '../auth/auth.service';
import { QrScanner } from '../driver/qr-scanner/qr-scanner';
import { Receipt } from '../receipt/receipt';
import { ReceiptForm } from '../receipt/receipt-form';
import { PickupPointReception } from './pickup-point-reception';
import { PickupPointService, PointParcel } from './pickup-point.service';

/** Outcome of the last scan or handover. */
interface Result {
  readonly right: boolean;
  readonly text: string;
}

/**
 * Pickup point view (PTO-03): the parcels waiting to be collected, and their
 * handover to the recipient by scanning the parcel's QR code, and reception
 * of prepaid parcels.
 */
@Component({
  selector: 'app-pickup-point-home',
  imports: [QrScanner, PickupPointReception, ReceiptForm, RouterLink],
  templateUrl: './pickup-point-home.html',
  styleUrl: './pickup-point-home.css',
})
export class PickupPointHome {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  private readonly point = inject(PickupPointService);
  private readonly notice = viewChild.required<ElementRef<HTMLDialogElement>>('notice');

  protected readonly user = this.auth.user;
  protected readonly parcels = signal<readonly PointParcel[] | null>(null);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly scanning = signal(false);
  protected readonly receiving = signal(false);
  protected readonly closeCamera = $localize`Close camera`;
  protected readonly scanParcel = $localize`Scan parcel`;

  /** "since dd/mm hh:mm" from the stored `YYYY-MM-DD HH:MM:SS`. */
  protected sinceText(arrived: string): string {
    const day = `${arrived.slice(8, 10)}/${arrived.slice(5, 7)}`;
    return $localize`since ${day}:day: ${arrived.slice(11, 16)}:time:`;
  }
  protected readonly result = signal<Result | null>(null);
  /** The scanned parcel, waiting for the point to confirm the handover. */
  protected readonly handing = signal<PointParcel | null>(null);
  /** The receiver's ID and signature for that parcel. */
  protected readonly receipt = signal<Receipt | null>(null);

  constructor() {
    afterRenderEffect(() => {
      const notice = this.notice().nativeElement;
      if (!this.handing()) notice.close();
      else if (!notice.open) notice.showModal();
    });
    void this.load();
  }

  protected async load(): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    try {
      this.parcels.set(await this.point.parcels());
    } catch (error) {
      this.error.set(failure(error));
    } finally {
      this.busy.set(false);
    }
  }

  protected toggleScanner(): void {
    this.result.set(null);
    this.scanning.update((scanning) => !scanning);
  }

  /** Only a parcel of the list can be handed over; the API checks it again. */
  protected onScanned(code: string): void {
    const parcel = this.parcels()?.find(({ qr_code }) => qr_code === code);
    if (!parcel) {
      this.result.set({
        right: false,
        text: $localize`${code}:code: is not waiting at this point.`,
      });
      return;
    }
    // The camera must not read another parcel behind the notice.
    this.scanning.set(false);
    this.result.set(null);
    this.receipt.set(null);
    this.handing.set(parcel);
  }

  protected async handover(): Promise<void> {
    const parcel = this.handing();
    const receipt = this.receipt();
    if (!parcel || !receipt) return;
    this.busy.set(true);
    try {
      await this.point.handover(parcel.qr_code, receipt);
      this.result.set({ right: true, text: $localize`${parcel.tracking_code}:code: handed over.` });
      this.parcels.update((list) => list?.filter(({ id }) => id !== parcel.id) ?? null);
    } catch (error) {
      // Another device may have handed it over already: the list is read again.
      this.result.set({ right: false, text: failure(error) });
      void this.load();
    } finally {
      this.busy.set(false);
      this.handing.set(null);
    }
  }

  protected async logout(): Promise<void> {
    await this.auth.logout();
    // No returnUrl: the next login, maybe by another account, opens its own home.
    await this.router.navigate(['/login']);
  }
}

function failure(error: unknown): string {
  if (hasStatus(error, 403)) {
    return $localize`Your account is not the user of an active pickup point. Ask the logistics manager.`;
  }
  if (hasStatus(error, 404)) return $localize`That parcel is not waiting at this point.`;
  return errorMessage(error, $localize`There is no connection with the server. Try again.`);
}
