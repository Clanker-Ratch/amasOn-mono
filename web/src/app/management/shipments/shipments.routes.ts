import { Routes } from '@angular/router';
import { permissionGuard } from '../../auth/auth.guards';
import { CREATE_SHIPMENTS_PERMISSION } from './shipments.service';

export const shipmentRoutes: Routes = [
  {
    path: '',
    title: $localize`Shipments · amaSón`,
    loadComponent: () => import('./list/shipment-list').then((m) => m.ShipmentList),
  },
  {
    path: 'new',
    title: $localize`New shipment · amaSón`,
    canActivate: [permissionGuard(CREATE_SHIPMENTS_PERMISSION)],
    loadComponent: () => import('./new/new-shipment').then((m) => m.NewShipmentPage),
  },
  {
    path: ':id',
    title: $localize`Shipment · amaSón`,
    loadComponent: () => import('./detail/shipment-detail').then((m) => m.ShipmentDetail),
  },
  {
    path: ':id/label',
    title: $localize`Shipping label · amaSón`,
    loadComponent: () => import('./label/shipping-label').then((m) => m.ShippingLabel),
  },
];
