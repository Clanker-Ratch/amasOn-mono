import { Component } from '@angular/core';
import { CUSTOMERS, PICKUP_POINTS } from './kinds';
import { MasterDataPage } from './master-data-page';

/** Customers (WEB-05), for `customers.manage`. */
@Component({
  selector: 'app-customers',
  imports: [MasterDataPage],
  template: '<app-master-data-page [kind]="kind" />',
})
export class CustomersPage {
  protected readonly kind = CUSTOMERS;
}

/** Pickup points (WEB-05), for `settings.manage`. */
@Component({
  selector: 'app-pickup-points',
  imports: [MasterDataPage],
  template: '<app-master-data-page [kind]="kind" />',
})
export class PickupPointsPage {
  protected readonly kind = PICKUP_POINTS;
}
