import { Component } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';

/**
 * The seller panel (SEL-01, SEL-02): the tabs of its sections. Each section
 * is a route, so a seller can open one directly and the browser's Back works.
 */
@Component({
  selector: 'app-seller-layout',
  imports: [RouterLink, RouterLinkActive, RouterOutlet],
  template: `
    <nav class="tabs" aria-label="Seller panel" i18n-aria-label>
      <a routerLink="." routerLinkActive="active" [routerLinkActiveOptions]="{ exact: true }" i18n
        >My products</a
      >
      <a routerLink="sales" routerLinkActive="active" i18n>Sales</a>
      <a routerLink="payouts" routerLinkActive="active" i18n>Payouts</a>
      <a routerLink="agreement" routerLinkActive="active" i18n>Agreement</a>
      <a routerLink="/password" i18n>Change password</a>
    </nav>
    <router-outlet />
  `,
  styleUrl: './seller-layout.css',
  host: { class: 'brand-store' },
})
export class SellerLayout {}
