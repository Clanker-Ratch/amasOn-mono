import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { formatPrice } from '../shipments/shipments.service';
import {
  Dashboard,
  DashboardService,
  PendingTask,
  TASK_VIEWS,
  TaskView,
} from './dashboard.service';

/**
 * Home of the management web (PAN-01): what happened today and what is left
 * to do. The API decides which parts each role sees.
 */
@Component({
  selector: 'app-home',
  imports: [RouterLink],
  templateUrl: './home.html',
  styleUrl: './home.css',
})
export class Home {
  private readonly service = inject(DashboardService);

  protected readonly user = inject(AuthService).user;
  protected readonly dashboard = signal<Dashboard | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly formatPrice = formatPrice;

  constructor() {
    void this.load();
  }

  protected async load(): Promise<void> {
    this.error.set(null);
    try {
      this.dashboard.set(await this.service.today());
    } catch (error) {
      this.error.set(errorMessage(error, $localize`The dashboard could not be loaded.`));
    }
  }

  /** A task the web does not know yet still shows, under its code. */
  protected view(task: PendingTask): TaskView {
    return TASK_VIEWS[task.task] ?? { label: task.task };
  }

  /** Names the parts of the page the API could not compute, in words. */
  protected unavailableParts(dashboard: Dashboard): string[] {
    return (dashboard.unavailable ?? []).map((part) =>
      part === 'shipments'
        ? $localize`Shipments`
        : part === 'invoices'
          ? $localize`Invoices`
          : this.view({ task: part, count: 0 }).label,
    );
  }

  protected nothingPending(dashboard: Dashboard): boolean {
    return dashboard.pending.every((task) => task.count === 0);
  }
}
