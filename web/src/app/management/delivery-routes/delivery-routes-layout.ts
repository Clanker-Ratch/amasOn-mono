import { Component, inject } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { AuthService } from '../../auth/auth.service';

/** The pages of the logistics manager's routes (RUT-04), as tabs. */
@Component({
  selector: 'app-delivery-routes-layout',
  imports: [RouterLink, RouterLinkActive, RouterOutlet],
  template: `
    <nav class="tabs" aria-label="Routes">
      <a routerLink="." routerLinkActive="active" [routerLinkActiveOptions]="{ exact: true }"
        >Today's routes</a
      >
      <a routerLink="scan" routerLinkActive="active">Warehouse scan</a>
      @if (canManageFleet) {
        <a routerLink="vehicles" routerLinkActive="active">Vehicles</a>
        <a routerLink="bases" routerLinkActive="active">Bases</a>
      }
    </nav>
    <router-outlet />
  `,
  styleUrl: './delivery-routes.css',
})
export class DeliveryRoutesLayout {
  protected readonly canManageFleet = inject(AuthService).hasPermission('fleet.manage');
}
