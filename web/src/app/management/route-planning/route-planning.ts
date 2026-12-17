import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { PlannedRoute, RoutePlanningService } from './route-planning.service';

/**
 * The routes of a day (RUT-02): the system proposes one per vehicle, and the
 * logistics manager reorders the stops and confirms it. Nothing goes out for
 * delivery before that.
 */
@Component({
  selector: 'app-route-planning',
  templateUrl: './route-planning.html',
  styleUrl: './route-planning.css',
})
export class RoutePlanning {
  private readonly service = inject(RoutePlanningService);

  /** Today, in the browser's calendar, as the date input wants it. */
  protected readonly date = signal(new Date().toLocaleDateString('sv'));
  protected readonly routes = signal<PlannedRoute[] | null>(null);
  protected readonly error = signal<string | null>(null);
  /** Set while a request runs, so a double click cannot send two. */
  protected readonly busy = signal(false);

  constructor() {
    void this.load();
  }

  protected setDate(date: string): void {
    this.date.set(date);
    void this.load();
  }

  protected load(): Promise<void> {
    return this.run(async () => this.routes.set(await this.service.routes(this.date())), true);
  }

  protected propose(): Promise<void> {
    return this.run(async () => this.routes.set(await this.service.propose(this.date())));
  }

  /** Moves a stop one place up (`-1`) or down (`1`) and saves the new order. */
  protected move(route: PlannedRoute, index: number, step: -1 | 1): Promise<void> {
    const ids = route.stops.map((stop) => stop.id);
    const target = index + step;
    if (target < 0 || target >= ids.length) return Promise.resolve();
    [ids[index], ids[target]] = [ids[target], ids[index]];
    return this.run(async () => this.replace(await this.service.reorder(route.id, ids)));
  }

  protected confirm(route: PlannedRoute): Promise<void> {
    return this.run(async () => this.replace(await this.service.confirm(route.id)));
  }

  /** The expected arrival as the hour and minutes in Madrid, `09:42`. */
  protected arrival(time: string | null): string {
    return time
      ? new Date(time).toLocaleTimeString('es-ES', {
          hour: '2-digit',
          minute: '2-digit',
          timeZone: 'Europe/Madrid',
        })
      : '';
  }

  protected statusLabel(status: PlannedRoute['status']): string {
    return { proposed: 'Proposed', confirmed: 'Confirmed', in_progress: 'On the road' }[status];
  }

  private replace(updated: PlannedRoute): void {
    this.routes.update((routes) => routes?.map((r) => (r.id === updated.id ? updated : r)) ?? null);
  }

  private async run(action: () => Promise<void>, firstLoad = false): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    if (firstLoad) this.routes.set(null);
    try {
      await action();
    } catch (error) {
      this.error.set(errorMessage(error, 'Could not complete the request. Try again.'));
      // A conflict means the screen is out of date: show what the API has.
      if (firstLoad) this.routes.set([]);
    } finally {
      this.busy.set(false);
    }
  }
}
