import { Component, OnInit, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { Alert, AlertsService, formatCreatedAt } from './alerts.service';

/** The bell of the management web with the alerts of the user's role (NOT-02). */
@Component({
  selector: 'app-notification-bell',
  templateUrl: './notification-bell.html',
  styleUrl: './notification-bell.css',
  host: { '(keydown.escape)': 'open.set(false)' },
})
export class NotificationBell implements OnInit {
  private readonly service = inject(AlertsService);

  protected readonly open = signal(false);
  protected readonly unread = signal(0);
  protected readonly bellLabel = computed(() =>
    this.unread() ? $localize`Alerts, ${this.unread()} unread` : $localize`Alerts`,
  );
  protected readonly alerts = signal<readonly Alert[]>([]);
  protected readonly error = signal<string | null>(null);
  protected readonly formatCreatedAt = formatCreatedAt;

  ngOnInit(): void {
    void this.load();
  }

  protected toggle(): void {
    this.open.update((open) => !open);
    // Opening refreshes the list, so alerts written since the page loaded show up.
    if (this.open()) void this.load();
  }

  protected async markRead(alert: Alert): Promise<void> {
    try {
      await this.service.markRead(alert.id);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`The alert could not be marked as read.`));
      return;
    }
    this.error.set(null);
    this.alerts.update((alerts) =>
      alerts.map((each) => (each.id === alert.id ? { ...each, is_read: true } : each)),
    );
    this.unread.update((unread) => Math.max(0, unread - 1));
  }

  private async load(): Promise<void> {
    try {
      const list = await this.service.list();
      this.unread.set(list.unread);
      this.alerts.set(list.alerts);
      this.error.set(null);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`The alerts could not be loaded.`));
    }
  }
}
