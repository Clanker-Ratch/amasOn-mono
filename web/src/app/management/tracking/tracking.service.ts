import { DestroyRef, Injectable, InjectionToken, inject, signal } from '@angular/core';
import { LiveSocket, LiveSocketConfig, liveSocketConfig } from '../../api/live-socket';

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

/** Where the tracking socket is and how to authenticate. */
export const TRACKING_CONFIG = new InjectionToken<LiveSocketConfig>('TRACKING_CONFIG', {
  factory: () => liveSocketConfig('/ws/tracking'),
});

/**
 * Live positions of the fleet, one per vehicle, from `/ws/tracking`.
 * Provided by the page that uses it, so the socket closes when the page does.
 */
@Injectable()
export class TrackingService {
  private readonly latest = signal<ReadonlyMap<string, VehiclePosition>>(new Map());
  private readonly socket = new LiveSocket(inject(TRACKING_CONFIG), (data) => {
    const position = parsePosition(data);
    if (position) {
      this.latest.update((positions) => new Map(positions).set(position.vehicle, position));
    }
  });

  /** Last known position of each vehicle. */
  readonly positions = this.latest.asReadonly();
  readonly status = this.socket.status;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.socket.close());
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
