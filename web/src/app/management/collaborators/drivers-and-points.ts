import { Component, inject } from '@angular/core';
import { AuthService } from '../../auth/auth.service';
import { PickupPointsPage } from '../master-data/pages';
import { Collaborators } from './collaborators';

/**
 * Logistics › Drivers and points: the outside drivers and pickup points
 * (COL-01) and the pickup points (WEB-05) on one page (PO decision, #403).
 * Each part shows only with its own permission; the API checks it again.
 */
@Component({
  selector: 'app-drivers-and-points',
  imports: [Collaborators, PickupPointsPage],
  template: `
    @if (auth.allows({ permission: 'logistics.collaborators.approve' })) {
      <app-collaborators />
    }
    @if (auth.allows({ permission: 'settings.manage' })) {
      <app-pickup-points />
    }
  `,
  styles: `
    :host {
      display: grid;
      gap: 2.5rem;
    }
  `,
})
export class DriversAndPoints {
  protected readonly auth = inject(AuthService);
}
