import { Component } from '@angular/core';
import { RouterLink } from '@angular/router';
import { StoreFooter } from '../store/store-footer';
import { StoreHeader } from '../store/store-header';

/** What personal data the web keeps. Update it when a feature stores something new. */
@Component({
  selector: 'app-privacy-policy',
  imports: [RouterLink, StoreHeader, StoreFooter],
  template: `
    <main class="page">
      <app-store-header />
      <p><a class="button secondary back" routerLink="/store" i18n>← Store home</a></p>
      <h1 i18n>Privacy</h1>
      <h2 i18n>What we keep</h2>
      <p i18n>Your account: name, tax ID, email, phone and address.</p>
      <p i18n>
        Your orders and shipments: the products, and the name, address and contact details of the
        sender and the recipient.
      </p>
      <p i18n>
        At delivery: the ID number and the signature of the person who receives the parcel.
      </p>
      <p i18n>
        If you apply to be a collaborator: the details of your application and the image of your tax
        ID.
      </p>
      <h2 i18n>What we use it for</h2>
      <p i18n>To manage your account, deliver your orders and parcels, and answer your tickets.</p>
      <h2 i18n>Who else receives it</h2>
      <p i18n>
        The driver and the pickup point see what they need to deliver your parcel. Redsys handles
        the payment: we never see your card. The maps come from OpenStreetMap.
      </p>
      <h2 i18n>Your rights</h2>
      <p i18n>
        You can ask to see, correct or delete your data from the
        <a routerLink="/help">Help</a> page.
      </p>
      <app-store-footer />
    </main>
  `,
  styleUrl: '../store/store.css',
  host: { class: 'brand-store' },
})
export class PrivacyPolicy {}
