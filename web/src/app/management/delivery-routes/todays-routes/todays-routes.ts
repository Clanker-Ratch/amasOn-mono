import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../../api/api-error';
import {
  DeliveryRoute,
  DeliveryRoutesService,
  ROUTE_STATUS_LABELS,
  moveStop,
} from '../delivery-routes.service';

/**
 * Today's routes (RUT-04): the system proposes one route per vehicle with
 * the parcels assigned in the warehouse, and the logistics manager reorders
 * its stops and confirms it. A driver can only start a confirmed route.
 */
@Component({
  selector: 'app-todays-routes',
  templateUrl: './todays-routes.html',
  styleUrl: '../delivery-routes.css',
})
export class TodaysRoutes {
  protected readonly aria = {
    route: (plate: string) => $localize`Route of ${plate}`,
    up: (code: string | null) => $localize`Move ${code ?? $localize`stop`} up`,
    down: (code: string | null) => $localize`Move ${code ?? $localize`stop`} down`,
  };

  private readonly service = inject(DeliveryRoutesService);

  protected readonly routes = signal<DeliveryRoute[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly labels = ROUTE_STATUS_LABELS;

  constructor() {
    this.service.routes().then(
      (routes) => this.routes.set(routes),
      (error) =>
        this.error.set(errorMessage(error, $localize`Could not load the routes. Try again.`)),
    );
  }

  protected async propose(): Promise<void> {
    await this.run(
      async () => {
        const routes = await this.service.propose();
        this.routes.set(routes);
        return routes.length
          ? routes.length === 1
            ? $localize`1 route proposed.`
            : $localize`${routes.length} routes proposed.`
          : $localize`No vehicle has parcels assigned for today.`;
      },
      $localize`Could not propose the routes. Try again.`,
    );
  }

  protected async move(route: DeliveryRoute, index: number, step: -1 | 1): Promise<void> {
    await this.run(
      async () => {
        this.update(await this.service.reorder(route.id, moveStop(route.stops, index, step)));
        return null;
      },
      $localize`Could not change the order. Try again.`,
    );
  }

  protected async confirm(route: DeliveryRoute): Promise<void> {
    await this.run(
      async () => {
        this.update(await this.service.confirm(route.id));
        return $localize`Route of ${route.vehicle.plate_number} confirmed.`;
      },
      $localize`Could not confirm the route. Try again.`,
    );
  }

  private update(route: DeliveryRoute): void {
    this.routes.update((routes) =>
      (routes ?? []).map((candidate) => (candidate.id === route.id ? route : candidate)),
    );
  }

  private async run(action: () => Promise<string | null>, fallback: string): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    this.notice.set(null);
    try {
      this.notice.set(await action());
    } catch (error) {
      this.error.set(errorMessage(error, fallback));
    } finally {
      this.busy.set(false);
    }
  }
}
