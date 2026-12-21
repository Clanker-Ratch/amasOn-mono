import { Component } from '@angular/core';
import { BASES, CUSTOMERS, PICKUP_POINTS } from './kinds';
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

/** The bases of the vehicles (#555), for `fleet.manage`. */
@Component({
  selector: 'app-bases',
  imports: [MasterDataPage],
  template: '<app-master-data-page [kind]="kind" />',
})
export class BasesPage {
  protected readonly kind = BASES;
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
