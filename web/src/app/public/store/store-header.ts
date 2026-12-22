import { Component, computed, inject } from '@angular/core';
import { RouterLink } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { homeUrl } from '../../auth/home-url';
import { BrandLogo } from '../../brand/brand-logo';
import { LanguageSelector } from '../../language/language-selector';
import { CartService } from './cart.service';

/** Header shared by every page of the store: brand, language, account and cart with its counter. */
@Component({
  selector: 'app-store-header',
  imports: [RouterLink, BrandLogo, LanguageSelector],
  template: `
    <header class="store-header">
      <a routerLink="/store" class="logo"><app-brand-logo /></a>
      <div class="actions">
        <app-language-selector />
        @if (accountUrl(); as url) {
          <a [routerLink]="url" class="button secondary account" i18n="@@accountHeading"
            >My account</a
          >
        } @else {
          <a routerLink="/login" class="button secondary account" i18n>Log in</a>
        }
        <a routerLink="/store/cart" class="button cart" i18n>Cart ({{ cart.count() }})</a>
      </div>
    </header>
  `,
  styles: `
    .store-header {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 0.75rem;
      margin-bottom: 1.5rem;
      padding-bottom: 0.75rem;
      border-bottom: 2px solid var(--brand-light);
    }
    .logo {
      color: var(--brand-dark);
      font-size: 1.6rem;
      text-decoration: none;
    }
    .actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.75rem;
    }
  `,
})
export class StoreHeader {
  protected readonly cart = inject(CartService);
  private readonly auth = inject(AuthService);

  /** The view of the logged-in account; the store itself is not one. Null for a visitor. */
  protected readonly accountUrl = computed(() => {
    const user = this.auth.user();
    if (!user) return null;
    const home = homeUrl(user);
    return home === '/store' ? '/account' : home;
  });
}
