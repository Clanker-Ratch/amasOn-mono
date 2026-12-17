import { Component } from '@angular/core';
import { Marketplace } from '../marketplace/marketplace';
import { SellerList } from './list/seller-list';

/**
 * Sales › Sellers: the agreements with sellers (MKT-05) and the products they
 * publish (MKT-06) on one page (PO decision, #403). Both need
 * `marketplace.agreements.manage`.
 */
@Component({
  selector: 'app-sellers-page',
  imports: [SellerList, Marketplace],
  template: `
    <app-seller-list />
    <app-marketplace />
  `,
  styles: `
    :host {
      display: grid;
      gap: 2.5rem;
    }
  `,
})
export class SellersPage {}
