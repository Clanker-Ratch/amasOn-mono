import { Component } from '@angular/core';
import { RouterLink } from '@angular/router';
import { StoreFooter } from '../store/store-footer';
import { StoreHeader } from '../store/store-header';

/** Legal notice, linked from the store footer. */
@Component({
  selector: 'app-legal-notice',
  imports: [RouterLink, StoreHeader, StoreFooter],
  template: `
    <main class="page">
      <app-store-header />
      <p><a class="button secondary back" routerLink="/store" i18n>← Store home</a></p>
      <h1 i18n>Legal notice</h1>
      <h2 i18n>Who we are</h2>
      <p i18n>amaSón is a student project, not a registered company.</p>
      <h2 i18n>Payments</h2>
      <p i18n>Payments go through the test environment of Redsys: no real money is charged.</p>
      <h2 i18n>Products and shipments</h2>
      <p i18n>
        Each product shows the name of its seller. amaSón delivers the orders and the parcels sent
        from this website.
      </p>
      <h2 i18n>Contact</h2>
      <p i18n>Write to us from the <a routerLink="/help">Help</a> page.</p>
      <app-store-footer />
    </main>
  `,
  styleUrl: '../store/store.css',
  host: { class: 'brand-store' },
})
export class LegalNotice {}
