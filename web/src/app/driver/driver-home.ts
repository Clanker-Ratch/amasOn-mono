import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  effect,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { errorMessage, hasStatus } from '../api/api-error';
import { AuthService } from '../auth/auth.service';
import {
  DriverRoute,
  DriverRouteService,
  FailureReason,
  RouteStop,
  StopClosing,
} from './driver-route.service';
import { DriverAlerts } from './driver-alerts.service';
import { clearScans, saveScans, savedScans } from './load-check-storage';
import { PositionSender, SenderStatus } from './position-sender.service';
import { QrScanner } from './qr-scanner/qr-scanner';
import { Receipt } from '../receipt/receipt';
import { ReceiptForm } from '../receipt/receipt-form';

const STOP_TYPES: Readonly<Record<RouteStop['type'], string>> = {
  delivery: $localize`Delivery`,
  pickup: $localize`Return pickup`,
  pickup_point: $localize`Pickup point`,
};

/** Words to close each type of stop. */
const CLOSING_TEXT: Readonly<
  Record<RouteStop['type'], { question: string; confirm: string; done: string }>
> = {
  delivery: {
    question: $localize`Deliver this parcel?`,
    confirm: $localize`Confirm delivery`,
    done: $localize`Delivered`,
  },
  pickup: {
    question: $localize`Pick up this return?`,
    confirm: $localize`Confirm pickup`,
    done: $localize`Picked up`,
  },
  pickup_point: {
    question: $localize`Leave this parcel here?`,
    confirm: $localize`Confirm drop-off`,
    done: $localize`Dropped off`,
  },
};

const FAILURE_REASONS: readonly { reason: FailureReason; text: string }[] = [
  { reason: 'absent', text: $localize`Nobody was there` },
  { reason: 'wrong_address', text: $localize`Wrong address` },
  { reason: 'refused', text: $localize`The customer refused` },
];

const LOCATION_TEXT: Readonly<Record<SenderStatus, string>> = {
  off: '',
  locating: $localize`Looking for your location…`,
  sending: $localize`Sending your location`,
  reconnecting: $localize`No connection. Your location is not being sent.`,
  blocked: $localize`Location is blocked. Allow it for this site in the browser settings.`,
  unauthorized: $localize`Your location is not being sent. Log out and log in again.`,
};

/** Outcome of the last scan. */
interface ScanResult {
  readonly right: boolean;
  readonly text: string;
}

/**
 * Home of the driver app (APP-02): today's route. Before leaving, the driver
 * scans every parcel of the route; then starts it and closes its stops in order.
 */
@Component({
  selector: 'app-driver-home',
  imports: [QrScanner, ReceiptForm, RouterLink],
  providers: [PositionSender, DriverAlerts],
  templateUrl: './driver-home.html',
  styleUrl: './driver-home.css',
})
export class DriverHome {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  private readonly routes = inject(DriverRouteService);
  private readonly sender = inject(PositionSender);
  private readonly alerts = inject(DriverAlerts);
  private readonly checked = signal<ReadonlySet<string>>(new Set());
  private readonly notice = viewChild.required<ElementRef<HTMLDialogElement>>('notice');
  private readonly alarm = viewChild.required<ElementRef<HTMLDialogElement>>('alarm');

  protected readonly user = this.auth.user;
  protected readonly stopTypes = STOP_TYPES;
  protected readonly closingText = CLOSING_TEXT;
  protected readonly failureReasons = FAILURE_REASONS;

  protected readonly route = signal<DriverRoute | null>(null);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly scanning = signal(false);
  protected readonly result = signal<ScanResult | null>(null);
  /** Notice on screen about the current stop: confirm it, or say why it cannot be done. */
  protected readonly closeCamera = $localize`Close camera`;
  protected readonly scanParcel = $localize`Scan parcel`;
  protected readonly closing = signal<'confirm' | 'reason' | null>(null);
  /** The receiver's ID and signature, while a delivery is being confirmed. */
  protected readonly receipt = signal<Receipt | null>(null);
  /** The oldest cancellation the driver has not acknowledged (APP-04). */
  protected readonly cancellation = computed(() => {
    const alert = this.alerts.cancelled()[0];
    if (!alert) return null;
    const stop = this.route()?.stops.find(({ qr_code }) => qr_code === alert.qr_code);
    return { qr_code: alert.qr_code, stop };
  });

  /** Parcels that leave the warehouse on board. A return is still at the customer's. */
  protected readonly parcels = computed(() =>
    (this.route()?.stops ?? []).filter(
      (stop) => stop.status === 'pending' && stop.type !== 'pickup' && stop.qr_code !== null,
    ),
  );
  protected readonly missing = computed(() =>
    this.parcels().filter((stop) => !this.isChecked(stop)),
  );
  /** The only stop the driver can work on: stops cannot be skipped. */
  protected readonly current = computed(() =>
    this.route()?.status === 'in_progress'
      ? this.route()!.stops.find((stop) => stop.status === 'pending')
      : undefined,
  );
  protected readonly canScan = computed(() =>
    this.route()?.status === 'confirmed' ? this.missing().length > 0 : !!this.current()?.qr_code,
  );
  protected readonly location = computed(() => ({
    text: LOCATION_TEXT[this.sender.status()],
    failed: ['reconnecting', 'blocked', 'unauthorized'].includes(this.sender.status()),
  }));

  constructor() {
    afterRenderEffect(() => {
      const notice = this.notice().nativeElement;
      if (!this.closing()) notice.close();
      else if (!notice.open) notice.showModal();
    });
    effect(() => {
      // Nothing else is done until the driver reads it: no camera, no notice.
      if (!this.cancellation()) return;
      this.scanning.set(false);
      this.closing.set(null);
    });
    afterRenderEffect(() => {
      const alarm = this.alarm().nativeElement;
      if (!this.cancellation()) alarm.close();
      else if (!alarm.open) alarm.showModal();
    });
    void this.load();
  }

  protected load(): Promise<void> {
    return this.request(() => this.routes.today());
  }

  /** The cancelled stop leaves the route, so the route is read again. */
  protected async acknowledge(): Promise<void> {
    this.alerts.acknowledge();
    if (!this.alerts.cancelled().length) await this.load();
  }

  protected start(): Promise<void> {
    return this.request(() => this.routes.start(this.parcels().map((stop) => stop.qr_code!)));
  }

  protected ask(closing: 'confirm' | 'reason'): void {
    // The camera must not read another parcel behind the notice.
    this.scanning.set(false);
    this.receipt.set(null);
    this.closing.set(closing);
  }

  /** Only a parcel handed to its customer is signed for. */
  protected needsReceipt(stop: RouteStop): boolean {
    return stop.type === 'delivery' && stop.qr_code !== null;
  }

  protected confirm(stop: RouteStop): Promise<void> {
    const receipt = this.receipt();
    if (!this.needsReceipt(stop)) return this.close({ result: 'done', qr_code: stop.qr_code });
    if (!receipt) return Promise.resolve();
    return this.close({ result: 'done', qr_code: stop.qr_code, receipt });
  }

  protected async close(closing: StopClosing): Promise<void> {
    const stop = this.current()!;
    if (this.isCancelled(stop.qr_code)) {
      this.closing.set(null);
      this.result.set(cancelledResult(stop.qr_code!));
      return;
    }
    await this.request(() => this.routes.close(stop.id, closing));
    this.closing.set(null);
    if (this.error()) return;
    const done = closing.result === 'done';
    const outcome = done ? CLOSING_TEXT[stop.type].done : $localize`Not completed`;
    this.result.set({
      right: done,
      text: $localize`Stop ${stop.order}:order:: ${outcome}:outcome:.`,
    });
  }

  protected isChecked(stop: RouteStop): boolean {
    return stop.qr_code !== null && this.checked().has(stop.qr_code);
  }

  protected toggleScanner(): void {
    this.result.set(null);
    this.scanning.update((scanning) => !scanning);
  }

  protected onScanned(code: string): void {
    const result = this.isCancelled(code)
      ? cancelledResult(code)
      : this.route()?.status === 'confirmed'
        ? this.checkLoad(code)
        : this.checkStop(code);
    this.result.set(result);
    // While loading, the camera stays open from one parcel to the next.
    if (!result.right) return;
    if (this.current()) this.ask('confirm');
    else if (!this.missing().length) this.scanning.set(false);
  }

  protected async logout(): Promise<void> {
    await this.auth.logout();
    // No returnUrl: the next login, maybe by another account, opens its own home.
    await this.router.navigate(['/login']);
  }

  /** Before leaving: every parcel of the route must be on board, and no other. */
  private checkLoad(code: string): ScanResult {
    const stop = this.parcels().find(({ qr_code }) => qr_code === code);
    if (!stop) {
      // The driver carries the labels of the returns, to stick them on the
      // parcels at the customer's, so one of them can be scanned by mistake.
      const pickup = this.route()?.stops.find(
        ({ type, qr_code }) => type === 'pickup' && qr_code === code,
      );
      return {
        right: false,
        text: pickup
          ? $localize`${code}:code: is a return to pick up at stop ${pickup.order}:order:, not a parcel to load.`
          : $localize`${code}:code: is not on your route. Do not load it.`,
      };
    }
    if (this.isChecked(stop)) {
      return { right: true, text: $localize`${code}:code: was already checked.` };
    }
    this.checked.update((codes) => new Set(codes).add(code));
    saveScans(this.route()!.id, [...this.checked()]);
    return { right: true, text: $localize`${code}:code: is on board.` };
  }

  /** On the route: the parcel must be the one of the current stop. */
  private checkStop(code: string): ScanResult {
    const current = this.current();
    if (current?.qr_code === code) {
      return { right: true, text: $localize`${code}:code: is the parcel for this stop.` };
    }
    const other = this.route()?.stops.find(({ qr_code }) => qr_code === code);
    return {
      right: false,
      text: other
        ? $localize`Wrong parcel: ${code}:code: is for stop ${other.order}:order:.`
        : $localize`Wrong parcel: ${code}:code: is not on your route.`,
    };
  }

  private isCancelled(code: string | null): boolean {
    return code !== null && this.alerts.blocked().has(code);
  }

  private async request(call: () => Promise<DriverRoute | null>): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    this.result.set(null);
    try {
      this.show(await call());
    } catch (error) {
      this.error.set(
        hasStatus(error, 403)
          ? $localize`Your account has no driver role. Ask the logistics manager.`
          : errorMessage(error, $localize`There is no connection with the server. Try again.`),
      );
    } finally {
      this.busy.set(false);
    }
  }

  private show(route: DriverRoute | null): void {
    this.route.set(route);
    if (route) this.alerts.start();
    if (route?.status === 'confirmed') {
      this.checked.set(new Set(savedScans(route.id)));
    } else if (route) {
      clearScans();
      // Also after a reload in the middle of the route.
      this.sender.start(route.vehicle);
    }
  }
}

/** A cancelled parcel is never handed over, whatever the route still says. */
function cancelledResult(code: string): ScanResult {
  return { right: false, text: $localize`${code}:code: was cancelled. Do not deliver it.` };
}
