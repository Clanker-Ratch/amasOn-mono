import { Component, computed, inject, viewChild } from '@angular/core';
import { AuthService } from '../../auth/auth.service';
import { PICKUP_POINTS } from '../master-data/kinds';
import { MasterDataPage, RowAction } from '../master-data/master-data-page';
import { Collaborators } from './collaborators';

/**
 * Logistics › Drivers and points: the outside drivers and pickup points
 * (COL-01) and the pickup points (WEB-05) on one page (PO decision, #403).
 * Each part shows only with its own permission; the API checks it again.
 * A pickup point is listed once (#505): when both parts show, an approved
 * collaborator's point is revoked from its row in the pickup point list.
 */
@Component({
  selector: 'app-drivers-and-points',
  imports: [Collaborators, MasterDataPage],
  template: `
    @if (canApprove()) {
      <app-collaborators [pointsElsewhere]="canManagePoints()" (pointsChanged)="reloadPoints()" />
    }
    @if (canManagePoints()) {
      <app-master-data-page [kind]="pickupPoints" [rowAction]="canApprove() ? revoke : null" />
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
  private readonly auth = inject(AuthService);
  private readonly collaborators = viewChild(Collaborators);
  private readonly points = viewChild(MasterDataPage);

  protected readonly canApprove = computed(() =>
    this.auth.allows({ permission: 'logistics.collaborators.approve' }),
  );
  protected readonly canManagePoints = computed(() =>
    this.auth.allows({ permission: 'settings.manage' }),
  );
  protected readonly pickupPoints = PICKUP_POINTS;

  protected readonly revoke: RowAction = {
    label: $localize`Revoke`,
    applies: (record) => {
      const collaborator = record['collaborator_id'];
      return (
        typeof collaborator === 'number' && !!this.collaborators()?.isApprovedPoint(collaborator)
      );
    },
    run: (record) => this.collaborators()?.revokePointOf(record['collaborator_id'] as number),
  };

  protected reloadPoints(): void {
    this.points()?.reload();
  }
}
