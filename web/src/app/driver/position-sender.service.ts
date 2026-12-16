import { DestroyRef, Injectable, InjectionToken, computed, inject, signal } from '@angular/core';
import { LiveSocket, LiveSocketConfig, liveSocketConfig } from '../api/live-socket';
import { madridTimestamp } from '../api/madrid-time';

/** Where the positions socket is and how to authenticate. */
export const POSITIONS_CONFIG = new InjectionToken<LiveSocketConfig>('POSITIONS_CONFIG', {
  factory: () => liveSocketConfig('/ws/positions'),
});

/** Fixed by the specification for the driver app and the simulator. */
const SEND_EVERY_MS = 5_000;

export type SenderStatus =
  | 'off'
  /** The phone has not found its position yet. */
  | 'locating'
  | 'sending'
  | 'reconnecting'
  /** The driver or the phone does not allow the location. */
  | 'blocked'
  | 'unauthorized';

/**
 * Sends the phone's GPS position while the driver is on the route. Provided by
 * the driver page, so leaving it or logging out stops the positions.
 */
@Injectable()
export class PositionSender {
  private readonly config = inject(POSITIONS_CONFIG);
  private readonly socket = signal<LiveSocket | null>(null);
  private readonly position = signal<GeolocationPosition | null>(null);
  private readonly blocked = signal(false);
  private watch?: number;
  private timer?: ReturnType<typeof setInterval>;
  private wakeLock?: WakeLockSentinel;

  readonly status = computed<SenderStatus>(() => {
    const socket = this.socket();
    if (!socket) return 'off';
    if (this.blocked()) return 'blocked';
    const connection = socket.status();
    if (connection === 'unauthorized') return 'unauthorized';
    if (!this.position()) return 'locating';
    return connection === 'connected' ? 'sending' : 'reconnecting';
  });

  constructor() {
    inject(DestroyRef).onDestroy(() => this.stop());
  }

  /** `vehicle` is the plate number, the name on the tracking map. */
  start(vehicle: string): void {
    if (this.socket()) return;
    const socket = new LiveSocket(this.config);
    this.socket.set(socket);
    this.watch = navigator.geolocation.watchPosition(
      (position) => {
        this.blocked.set(false);
        this.position.set(position);
      },
      // Losing the signal in a tunnel is not the end: the watch goes on.
      (error) => this.blocked.set(error.code === error.PERMISSION_DENIED),
      { enableHighAccuracy: true },
    );
    this.timer = setInterval(() => {
      const position = this.position();
      if (position) socket.send(toMessage(vehicle, position));
    }, SEND_EVERY_MS);
    document.addEventListener('visibilitychange', this.keepScreenOn);
    this.keepScreenOn();
  }

  private stop(): void {
    const socket = this.socket();
    if (!socket) return;
    this.socket.set(null);
    socket.close();
    navigator.geolocation.clearWatch(this.watch!);
    clearInterval(this.timer);
    document.removeEventListener('visibilitychange', this.keepScreenOn);
    void this.wakeLock?.release();
  }

  /**
   * A locked phone pauses the page and its GPS. The browser drops the lock when
   * the driver changes to another app, so it is asked for again on the way back.
   */
  private readonly keepScreenOn = (): void => {
    if (document.visibilityState !== 'visible' || !('wakeLock' in navigator)) return;
    navigator.wakeLock.request('screen').then(
      (lock) => {
        if (this.socket()) this.wakeLock = lock;
        else void lock.release();
      },
      // Refused with a low battery: positions still go while the screen is on.
      () => undefined,
    );
  };
}

/** One position of `/ws/positions` (ADR 0003), with the time the GPS read it. */
function toMessage(vehicle: string, { coords, timestamp }: GeolocationPosition): object {
  return {
    vehicle,
    lat: coords.latitude,
    lon: coords.longitude,
    // The phone gives m/s, and nothing when it is not moving.
    speed: Math.round((coords.speed ?? 0) * 36) / 10,
    timestamp: madridTimestamp(new Date(timestamp)),
  };
}
