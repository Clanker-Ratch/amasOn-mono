import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';

/** `GET /api/v1/monitoring`: the status the `monitoring` service keeps (ADR 0009). */
export interface MonitoringStatus {
  readonly environment: string;
  readonly started_at: string | null;
  /** What needs attention now, in plain words. Empty when all is well. */
  readonly problems: readonly string[];
  readonly services: readonly ServiceStatus[];
  readonly broker: { readonly configured: boolean; readonly connected: boolean };
  readonly events: {
    readonly total: number;
    readonly by_type: readonly EventCount[];
    readonly dead_letters: readonly EventCount[];
  };
}

export interface ServiceStatus {
  readonly name: string;
  readonly health: 'unknown' | 'up' | 'down';
  readonly since: string | null;
  readonly checked_at: string | null;
  readonly latency_ms: number | null;
  readonly failures: number;
  readonly reason: string | null;
}

export interface EventCount {
  readonly name: string;
  readonly count: number;
  readonly last_at: string | null;
}

@Injectable({ providedIn: 'root' })
export class MonitoringService {
  private readonly http = inject(HttpClient);

  status(): Promise<MonitoringStatus> {
    return apiCall(this.http.get<MonitoringStatus>('/api/v1/monitoring'));
  }
}
