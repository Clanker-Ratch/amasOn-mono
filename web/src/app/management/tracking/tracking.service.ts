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

/** A vehicle that stayed too far from its route for too long (TRK-02). */
export interface RouteDeviation {
  readonly vehicle: string;
  readonly route_id: number;
  /** Distance to the route when the alarm was raised, in metres. */
  readonly distance_m: number;
  /** Limit of the route that was exceeded, in metres. */
  readonly threshold_m: number;
  /** ISO 8601 with the Madrid offset. */
  readonly timestamp: string;
}

/** Deviation alarms kept on screen; older ones are in the alerts of the bell. */
const MAX_DEVIATIONS = 50;

/** Where the tracking socket is and how to authenticate. */
export const TRACKING_CONFIG = new InjectionToken<LiveSocketConfig>('TRACKING_CONFIG', {
  factory: () => liveSocketConfig('/ws/tracking'),
});

/**
 * Live positions of the fleet, one per vehicle, and the deviation alarms
 * raised while the page is open, from `/ws/tracking`.
 * Provided by the page that uses it, so the socket closes when the page does.
 */
@Injectable()
export class TrackingService {
  private readonly latest = signal<ReadonlyMap<string, VehiclePosition>>(new Map());
  private readonly alarms = signal<readonly RouteDeviation[]>([]);
  private readonly socket = new LiveSocket(inject(TRACKING_CONFIG), (data) => {
    const position = parsePosition(data);
    if (position) {
      this.latest.update((positions) => new Map(positions).set(position.vehicle, position));
      return;
    }
    const deviation = parseDeviation(data);
    if (deviation) {
      this.alarms.update((alarms) => [deviation, ...alarms].slice(0, MAX_DEVIATIONS));
    }
  });

  /** Last known position of each vehicle. */
  readonly positions = this.latest.asReadonly();
  /** Deviation alarms received since the page opened, newest first. */
  readonly deviations = this.alarms.asReadonly();
  readonly status = this.socket.status;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.socket.close());
  }
}

/**
 * Reads one message from the socket. Returns null for anything that is not a
 * valid position, including the other event types the socket carries.
 */
export function parsePosition(data: unknown): VehiclePosition | null {
  const event = parseEvent(data);
  if (!event) return null;
  const { type, vehicle, lat, lon, speed, timestamp } = event;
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

/** Reads a deviation alarm (`"type": "deviation"`); null for anything else. */
export function parseDeviation(data: unknown): RouteDeviation | null {
  const event = parseEvent(data);
  if (!event) return null;
  const { type, vehicle, route_id, distance_m, threshold_m, timestamp } = event;
  const valid =
    type === 'deviation' &&
    typeof vehicle === 'string' &&
    vehicle.length > 0 &&
    Number.isInteger(route_id) &&
    isInRange(route_id, 1, Infinity) &&
    isInRange(distance_m, 0, Infinity) &&
    isInRange(threshold_m, 0, Infinity) &&
    typeof timestamp === 'string' &&
    !Number.isNaN(Date.parse(timestamp));
  return valid ? { vehicle, route_id, distance_m, threshold_m, timestamp } : null;
}

function parseEvent(data: unknown): Record<string, unknown> | null {
  if (typeof data !== 'string') return null;
  let event: unknown;
  try {
    event = JSON.parse(data);
  } catch {
    return null;
  }
  return typeof event === 'object' && event !== null ? (event as Record<string, unknown>) : null;
}

function isInRange(value: unknown, min: number, max: number): value is number {
  return typeof value === 'number' && value >= min && value <= max;
}
