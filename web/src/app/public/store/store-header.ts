import { Component, inject } from '@angular/core';
import { RouterLink } from '@angular/router';
import { BrandLogo } from '../../brand/brand-logo';
import { LanguageSelector } from '../../language/language-selector';
import { CartService } from './cart.service';

/** Header shared by every page of the store: brand, cart with its counter and language. */
@Component({
  selector: 'app-store-header',
  imports: [RouterLink, BrandLogo, LanguageSelector],
  template: `
    <header class="store-header">
      <a routerLink="/store" class="logo"><app-brand-logo brand="store" [showLabel]="false" /></a>
      <div class="actions">
        <app-language-selector />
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
      align-items: center;
      gap: 1rem;
    }
  `,
})
export class StoreHeader {
  protected readonly cart = inject(CartService);
}
