import { Injectable } from '@angular/core';
import { Alert, AlertList, AlertsService } from './alerts.service';

/**
 * Alerts kept in memory, empty unless a test adds some. Every test that
 * renders the management web provides it, because the bell is in its header.
 */
@Injectable()
export class FakeAlertsService extends AlertsService {
  alerts: Alert[] = [];

  async list(unread = false): Promise<AlertList> {
    return {
      unread: this.alerts.filter(({ is_read }) => !is_read).length,
      alerts: this.alerts.filter(({ is_read }) => !unread || !is_read),
    };
  }

  async markRead(id: number): Promise<void> {
    this.alerts = this.alerts.map((alert) =>
      alert.id === id ? { ...alert, is_read: true } : alert,
    );
  }
}
