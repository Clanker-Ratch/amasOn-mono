import { DestroyRef, Injectable, InjectionToken, inject, signal } from '@angular/core';
import { LiveSocket, LiveSocketConfig, liveSocketConfig } from '../api/live-socket';

/** Where the driver alerts socket is and how to authenticate. */
export const DRIVER_ALERTS_CONFIG = new InjectionToken<LiveSocketConfig>('DRIVER_ALERTS_CONFIG', {
  factory: () => liveSocketConfig('/ws/driver'),
});

/** Plays the urgent alarm. A token so tests do not need the Web Audio API. */
export const PLAY_ALARM = new InjectionToken<() => void>('PLAY_ALARM', {
  factory: () => playAlarm,
});

/** A parcel of the route cancelled while out for delivery (APP-04). */
export interface CancelledShipment {
  readonly shipment_id: number;
  readonly qr_code: string | null;
}

/**
 * Urgent alerts of `/ws/driver`. Provided by the driver page, so leaving it or
 * logging out closes the socket.
 */
@Injectable()
export class DriverAlerts {
  private readonly config = inject(DRIVER_ALERTS_CONFIG);
  private readonly alarm = inject(PLAY_ALARM);
  private readonly pending = signal<readonly CancelledShipment[]>([]);
  private readonly blockedCodes = signal<ReadonlySet<string>>(new Set());
  private socket?: LiveSocket;

  /** Cancellations the driver has not acknowledged yet, oldest first. */
  readonly cancelled = this.pending.asReadonly();
  /** QR codes that must never be delivered, even if the route still lists them. */
  readonly blocked = this.blockedCodes.asReadonly();

  constructor() {
    inject(DestroyRef).onDestroy(() => this.socket?.close());
  }

  start(): void {
    this.socket ??= new LiveSocket(this.config, (data) => this.receive(data));
  }

  /** The driver has read the oldest alert on screen. */
  acknowledge(): void {
    this.pending.update(([, ...rest]) => rest);
  }

  private receive(data: unknown): void {
    const alert = parse(data);
    if (!alert) return;
    if (alert.qr_code) {
      this.blockedCodes.update((codes) => new Set(codes).add(alert.qr_code!));
    }
    this.pending.update((alerts) => [...alerts, alert]);
    this.alarm();
  }
}

/** The socket only carries what the API sends, but a bad frame must not break the page. */
function parse(data: unknown): CancelledShipment | null {
  if (typeof data !== 'string') return null;
  try {
    const message = JSON.parse(data) as Record<string, unknown>;
    if (message['type'] !== 'shipment_cancelled' || typeof message['shipment_id'] !== 'number') {
      return null;
    }
    const qr = message['qr_code'];
    return { shipment_id: message['shipment_id'], qr_code: typeof qr === 'string' ? qr : null };
  } catch {
    return null;
  }
}

/** Three short beeps and a vibration: the driver may be looking at the road. */
function playAlarm(): void {
  navigator.vibrate?.([300, 150, 300, 150, 300]);
  try {
    const audio = new AudioContext();
    for (const start of [0, 0.45, 0.9]) {
      const tone = audio.createOscillator();
      tone.type = 'square';
      tone.frequency.value = 880;
      tone.connect(audio.destination);
      tone.start(audio.currentTime + start);
      tone.stop(audio.currentTime + start + 0.3);
    }
    setTimeout(() => void audio.close(), 2_000);
  } catch {
    // No audio on this phone: the full-screen alert and the vibration remain.
  }
}
