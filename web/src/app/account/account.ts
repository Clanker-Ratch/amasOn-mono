import { LanguageSelector } from '../language/language-selector';
import { Component, inject } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { BrandLogo } from '../brand/brand-logo';
import { AuthService } from '../auth/auth.service';

/**
 * Customer account area (PUB-03). Shipment history and invoices wait for
 * their API and for the PO's decision on what customers see of billing.
 */
@Component({
  selector: 'app-account',
  imports: [BrandLogo, RouterLink, LanguageSelector],
  template: `
    <main class="account">
      <app-language-selector />
      <h1><app-brand-logo [general]="true" /></h1>
      <p i18n>
        Logged in as <strong>{{ auth.user()?.email }}</strong>
      </p>
      <nav class="actions" i18n-aria-label aria-label="What you can do">
        <a routerLink="/send" i18n>Send a parcel</a>
        <a routerLink="/store" i18n>Go to the store</a>
        <a routerLink="/store/cart" i18n>My cart</a>
        <a routerLink="/pickup-points" i18n>Find a pickup point</a>
        <a routerLink="/help" i18n>Help</a>
      </nav>
      <p class="hint" i18n>Your shipment history and invoices will appear here.</p>
      <p i18n>
        <a routerLink="/collaborate">Become a collaborator</a>: driver, pickup point or seller.
      </p>
      <button type="button" (click)="logout()" i18n>Log out</button>
    </main>
  `,
  styles: `
    .account {
      display: grid;
      gap: 0.9rem;
      width: min(100%, 32rem);
      margin: 0 auto;
      padding: 1.5rem 1rem;
    }
    .actions {
      display: grid;
      gap: 0.5rem;
    }
    h1 {
      margin: 0;
      color: var(--brand);
    }
  `,
})
export class Account {
  protected readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  protected async logout(): Promise<void> {
    await this.auth.logout();
    await this.router.navigateByUrl('/login');
  }
}
