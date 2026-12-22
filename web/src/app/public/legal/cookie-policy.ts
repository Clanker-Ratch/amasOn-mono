import { Component } from '@angular/core';
import { RouterLink } from '@angular/router';
import { StoreFooter } from '../store/store-footer';
import { StoreHeader } from '../store/store-header';

/** What the web stores in the browser. Update it when a cookie is added. */
@Component({
  selector: 'app-cookie-policy',
  imports: [RouterLink, StoreHeader, StoreFooter],
  template: `
    <main class="page">
      <app-store-header />
      <p><a class="button secondary back" routerLink="/store" i18n>← Store home</a></p>
      <h1 i18n>Cookies</h1>
      <p i18n>
        We only use what the website needs to work. There are no advertising or analytics cookies.
      </p>
      <h2 i18n>What we store in your browser</h2>
      <ul>
        <li i18n><strong>lang</strong>: the language you chose, for one year.</li>
        <li i18n><strong>amason_refresh</strong>: keeps you logged in, for up to 8 hours.</li>
        <li i18n>
          Your cart and a mark that you are logged in, in the local storage of the browser.
        </li>
      </ul>
      <app-store-footer />
    </main>
  `,
  styleUrl: '../store/store.css',
  host: { class: 'brand-store' },
})
export class CookiePolicy {}
