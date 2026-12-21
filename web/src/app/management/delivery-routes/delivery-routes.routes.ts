import { Routes } from '@angular/router';
import { permissionGuard } from '../../auth/auth.guards';
import { DeliveryRoutesLayout } from './delivery-routes-layout';

export const deliveryRoutes: Routes = [
  {
    path: '',
    component: DeliveryRoutesLayout,
    children: [
      {
        path: '',
        title: "Today's routes · amaSón",
        loadComponent: () => import('./todays-routes/todays-routes').then((m) => m.TodaysRoutes),
      },
      {
        path: 'scan',
        title: 'Warehouse scan · amaSón',
        loadComponent: () => import('./scan/warehouse-scan').then((m) => m.WarehouseScan),
      },
      {
        // The vehicle list of the API needs the fleet permission.
        path: 'vehicles',
        title: 'Vehicles · amaSón',
        canActivate: [permissionGuard('fleet.manage')],
        loadComponent: () => import('./vehicles/vehicle-list').then((m) => m.VehicleList),
      },
      {
        path: 'bases',
        title: 'Bases · amaSón',
        canActivate: [permissionGuard('fleet.manage')],
        loadComponent: () => import('../master-data/pages').then((m) => m.BasesPage),
      },
    ],
  },
];
