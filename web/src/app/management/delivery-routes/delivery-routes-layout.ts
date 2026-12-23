import { Component, inject } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { AuthService } from '../../auth/auth.service';

/** The pages of the logistics manager's routes (RUT-04), as tabs. */
@Component({
  selector: 'app-delivery-routes-layout',
  imports: [RouterLink, RouterLinkActive, RouterOutlet],
  template: `
    <nav i18n-aria-label class="tabs" aria-label="Routes">
      <a i18n routerLink="." routerLinkActive="active" [routerLinkActiveOptions]="{ exact: true }"
        >Today's routes</a
      >
      <a i18n routerLink="scan" routerLinkActive="active">Warehouse scan</a>
      @if (canManageFleet) {
        <a i18n routerLink="vehicles" routerLinkActive="active">Vehicles</a>
        <a i18n routerLink="bases" routerLinkActive="active">Bases</a>
      }
    </nav>
    <router-outlet />
  `,
  styleUrl: './delivery-routes.css',
})
export class DeliveryRoutesLayout {
  protected readonly canManageFleet = inject(AuthService).hasPermission('fleet.manage');
}
