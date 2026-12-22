import { Component, DestroyRef, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { formatSentAt } from '../mail/mail.service';
import { MonitoringService, MonitoringStatus } from './monitoring.service';

/** The monitoring service checks every 30 seconds; reading more often shows nothing new. */
export const MONITORING_REFRESH_MS = 30_000;

/**
 * Health of the services and the events between them (ADR 0009), for the
 * administrator. The API checks that the caller is one.
 */
@Component({
  selector: 'app-monitoring',
  templateUrl: './monitoring.html',
  styleUrl: './monitoring.css',
})
export class Monitoring {
  private readonly service = inject(MonitoringService);

  protected readonly status = signal<MonitoringStatus | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly formatDate = (value: string | null) => (value ? formatSentAt(value) : '—');

  constructor() {
    void this.load();
    const timer = setInterval(() => void this.load(), MONITORING_REFRESH_MS);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
  }

  protected async load(): Promise<void> {
    try {
      this.status.set(await this.service.status());
      this.error.set(null);
    } catch (error) {
      // The last status stays on screen, marked as stale by the error.
      this.error.set(errorMessage(error, 'The monitoring status could not be loaded.'));
    }
  }
}
