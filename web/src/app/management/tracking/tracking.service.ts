import { DestroyRef, Injectable, InjectionToken, inject, signal } from '@angular/core';
import { ApiSession } from '../../auth/api-session';

/** A vehicle position as `/ws/tracking` sends it (ADR 0003). */
export interface VehiclePosition {
  readonly vehicle: string;
  readonly lat: number;
  readonly lon: number;
  /** km/h. */
  readonly speed: number;
  /** ISO 8601 with the Madrid offset, such as `2026-12-11T11:46:00+01:00`. */
  readonly timestamp: string;
}

export type TrackingStatus = 'connecting' | 'connected' | 'reconnecting' | 'unauthorized';

export interface TrackingConfig {
  readonly url: string;
  /** The user's access token, read at each connection because it changes. */
  readonly token: () => string | null;
  /** Gets a new access token; false when the session is over. */
  readonly renew: () => Promise<boolean>;
}

/**
 * Where the tracking socket is and how to authenticate. In development the
 * Angular dev server proxies `/ws` to the API (see `proxy.conf.json`).
 */
export const TRACKING_CONFIG = new InjectionToken<TrackingConfig>('TRACKING_CONFIG', {
  factory: () => {
    const session = inject(ApiSession);
    return {
      url: `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws/tracking`,
      token: () => session.accessToken(),
      renew: () => session.refresh(),
    };
  },
});

/** Close code the API uses for a missing or wrong token (ADR 0003). */
const POLICY_VIOLATION = 1008;
const FIRST_RETRY_MS = 1_000;
const MAX_RETRY_MS = 30_000;

/**
 * Live positions of the fleet, one per vehicle, from `/ws/tracking`.
 * Provided by the page that uses it, so the socket closes when the page does.
 */
@Injectable()
export class TrackingService {
  private readonly config = inject(TRACKING_CONFIG);
  private readonly latest = signal<ReadonlyMap<string, VehiclePosition>>(new Map());
  private readonly state = signal<TrackingStatus>('connecting');
  private socket?: WebSocket;
  private retryTimer?: ReturnType<typeof setTimeout>;
  private retryMs = FIRST_RETRY_MS;
  private stopped = false;
  /** One new token per rejection, so a user without the permission is not retried forever. */
  private renewed = false;

  /** Last known position of each vehicle. */
  readonly positions = this.latest.asReadonly();
  readonly status = this.state.asReadonly();

  constructor() {
    inject(DestroyRef).onDestroy(() => this.stop());
    this.connect();
  }

  private connect(): void {
    const socket = new WebSocket(this.config.url);
    this.socket = socket;
    socket.onopen = () => {
      socket.send(JSON.stringify({ token: this.config.token() }));
      this.state.set('connected');
      this.retryMs = FIRST_RETRY_MS;
    };
    socket.onmessage = (event) => {
      const position = parsePosition(event.data);
      if (position) {
        // The token was accepted: a later rejection may renew it again.
        this.renewed = false;
        this.latest.update((positions) => new Map(positions).set(position.vehicle, position));
      }
    };
    socket.onclose = (event) => {
      if (this.stopped) return;
      // The access token lasts 15 minutes and the map stays open all day: an
      // expired token is renewed once. Retrying with the same one would be
      // rejected again.
      if (event.code === POLICY_VIOLATION) {
        if (this.renewed) {
          this.state.set('unauthorized');
          return;
        }
        this.renewed = true;
        this.state.set('reconnecting');
        void this.config.renew().then((renewed) => {
          if (this.stopped) return;
          if (renewed) this.connect();
          else this.state.set('unauthorized');
        });
        return;
      }
      this.state.set('reconnecting');
      // Back off so a stopped API is not hammered, but keep trying: the
      // dashboard stays open all day and must recover from API restarts.
      this.retryTimer = setTimeout(() => this.connect(), this.retryMs);
      this.retryMs = Math.min(this.retryMs * 2, MAX_RETRY_MS);
    };
  }

  private stop(): void {
    this.stopped = true;
    clearTimeout(this.retryTimer);
    this.socket?.close();
  }
}

/**
 * Reads one message from the socket. Returns null for anything that is not a
 * valid position, including other event types the socket will carry later
 * (deviation alarms, status changes).
 */
export function parsePosition(data: unknown): VehiclePosition | null {
  if (typeof data !== 'string') return null;
  let event: unknown;
  try {
    event = JSON.parse(data);
  } catch {
    return null;
  }
  if (typeof event !== 'object' || event === null) return null;
  const { type, vehicle, lat, lon, speed, timestamp } = event as Record<string, unknown>;
  const valid =
    type === 'position' &&
    typeof vehicle === 'string' &&
    vehicle.length > 0 &&
    isInRange(lat, -90, 90) &&
    isInRange(lon, -180, 180) &&
    isInRange(speed, 0, Infinity) &&
    typeof timestamp === 'string' &&
    !Number.isNaN(Date.parse(timestamp));
  return valid ? { vehicle, lat, lon, speed, timestamp } : null;
}

function isInRange(value: unknown, min: number, max: number): value is number {
  return typeof value === 'number' && value >= min && value <= max;
}
