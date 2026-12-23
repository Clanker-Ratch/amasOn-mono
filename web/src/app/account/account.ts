import { LanguageSelector } from '../language/language-selector';
import { Component, inject } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { BrandLogo } from '../brand/brand-logo';
import { AuthService } from '../auth/auth.service';
import { MyDetails } from './my-details';
import { MyInvoices } from './my-invoices';
import { MyOrders } from './my-orders';
import { MyShipments } from './my-shipments';

/** Customer account area (PUB-03). */
@Component({
  selector: 'app-account',
  imports: [BrandLogo, RouterLink, LanguageSelector, MyOrders, MyShipments, MyInvoices, MyDetails],
  template: `
    <main class="account">
      <header class="account-header">
        <app-brand-logo />
        <app-language-selector />
      </header>

      <section class="account-banner" aria-labelledby="account-heading">
        <div>
          <h1 id="account-heading" i18n="@@accountHeading">My account</h1>
          <p i18n>
            Logged in as <strong>{{ auth.user()?.email }}</strong>
          </p>
        </div>
        <button type="button" class="logout" (click)="logout()" i18n>Log out</button>
      </section>

      <h2 id="account-actions-heading" i18n>What you can do</h2>
      <nav class="account-actions" aria-labelledby="account-actions-heading">
        <a class="action-link" routerLink="/send"><span i18n>Send a parcel</span></a>
        <a class="action-link" routerLink="/store"><span i18n>Go to the store</span></a>
        <a class="action-link" routerLink="/store/cart"><span i18n>My cart</span></a>
        <a class="action-link" routerLink="/pickup-points"><span i18n>Find a pickup point</span></a>
        <a class="action-link" routerLink="/help"><span i18n>Help</span></a>
        <a class="action-link" routerLink="/password"><span i18n>Change password</span></a>
        <a class="action-link collaborator" routerLink="/collaborate">
          <span>
            <span i18n="@@accountCollaborate">Become a collaborator</span>
            <small i18n="@@accountCollaboratorRoles">Driver, pickup point or seller.</small>
          </span>
        </a>
      </nav>
      <!-- A collaborator can open this page too, but only customers have these. -->
      @if (auth.user()?.type === 'customer') {
        <app-my-orders />
        <app-my-shipments />
        <app-my-invoices />
        <app-my-details />
      }
    </main>
  `,
  styles: `
    :host {
      display: block;
      min-height: 100dvh;
    }
    .account {
      max-width: 1080px;
      box-sizing: border-box;
      margin: 0 auto;
      padding: 1.5rem 1rem;
    }
    .account-header {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 0.75rem;
      padding-bottom: 0.75rem;
      margin-bottom: 1.5rem;
      border-bottom: 2px solid var(--brand-light);
      color: var(--brand-dark);
      font-size: 1.6rem;
    }
    .account-banner {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 1rem;
      padding: clamp(1.25rem, 3vw, 2rem);
      border-radius: 12px;
      background: var(--brand);
      color: #fff;
    }
    .account-banner > div {
      min-width: 0;
    }
    .account-banner p {
      overflow-wrap: anywhere;
    }
    h1,
    .account-banner p {
      margin: 0;
    }
    h1 {
      font-size: clamp(1.8rem, 3.5vw, 2.5rem);
      margin-bottom: 0.5rem;
    }
    .logout {
      background: var(--surface);
      color: var(--brand-dark);
      border: 1px solid var(--surface);
      font-weight: 600;
      min-height: 44px;
    }
    .logout:hover {
      background: var(--brand-light);
    }
    h2 {
      margin: 1.75rem 0 0.75rem;
      color: var(--brand-dark);
    }
    .account-actions {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
      gap: 0.85rem;
    }
    .action-link {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 1rem;
      min-height: 5rem;
      box-sizing: border-box;
      padding: 1rem 1.25rem;
      background: var(--surface);
      color: var(--brand-dark);
      border: 1px solid var(--border);
      border-radius: 10px;
      text-decoration: none;
      font-weight: 600;
    }
    .action-link::after {
      content: '';
      flex: 0 0 0.5rem;
      height: 0.5rem;
      border-top: 2px solid currentColor;
      border-right: 2px solid currentColor;
      transform: rotate(45deg);
    }
    .action-link:hover {
      border-color: var(--brand);
      background: var(--brand-light);
    }
    .action-link:focus-visible,
    .logout:focus-visible {
      outline: 3px solid var(--accent);
      outline-offset: 3px;
    }
    .collaborator small {
      display: block;
      margin-top: 0.25rem;
      color: var(--muted);
      font-weight: 400;
    }
  `,
  host: { class: 'brand-store' },
})
export class Account {
  protected readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  protected async logout(): Promise<void> {
    await this.auth.logout();
    await this.router.navigateByUrl('/login');
  }
}
