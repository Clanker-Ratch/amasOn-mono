import { Component } from '@angular/core';
import { RouterLink } from '@angular/router';
import { BrandLogo } from '../../brand/brand-logo';

/** Footer shared by every page of the store. */
@Component({
  selector: 'app-store-footer',
  imports: [RouterLink, BrandLogo],
  template: `
    <footer class="store-footer">
      <app-brand-logo />
      <p class="hint" i18n>Products from local sellers, delivered by amaSón.</p>
      <div class="links">
        <a class="button secondary back" routerLink="/store/catalogue" i18n>All products</a>
        <a class="button secondary back" routerLink="/pickup-points" i18n>Pickup points</a>
        <a class="button secondary back" routerLink="/help" i18n>Help and contact</a>
        <a class="button secondary back" routerLink="/legal" i18n>Legal notice</a>
        <a class="button secondary back" routerLink="/privacy" i18n>Privacy</a>
        <a class="button secondary back" routerLink="/cookies" i18n>Cookies</a>
      </div>
    </footer>
  `,
  styles: `
    .store-footer {
      display: grid;
      justify-items: start;
      gap: 0.5rem;
      margin-top: 3rem;
      padding-top: 1.25rem;
      border-top: 2px solid var(--brand-light);
      color: var(--brand-dark);
    }
    p {
      margin: 0;
    }
    .links {
      display: flex;
      flex-wrap: wrap;
      gap: 0.5rem;
    }
  `,
})
export class StoreFooter {}
