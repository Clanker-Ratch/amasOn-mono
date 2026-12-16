import { Routes } from '@angular/router';
import { PreviewLayout } from './preview-layout';

// WEB-00 client preview, kept apart from the management web under /preview.
export const previewRoutes: Routes = [
  {
    path: '',
    component: PreviewLayout,
    children: [
      { path: '', pathMatch: 'full', redirectTo: 'send' },
      {
        path: 'send',
        title: 'Send a parcel · amaSón',
        loadComponent: () => import('./send-shipment/send-shipment').then((m) => m.SendShipment),
      },
      {
        path: 'track',
        title: 'Track a parcel · amaSón',
        loadComponent: () => import('./track-shipment/track-shipment').then((m) => m.TrackShipment),
      },
      {
        path: 'driver',
        title: 'Driver view · amaSón',
        loadComponent: () => import('./driver-route/driver-route').then((m) => m.DriverRoute),
      },
    ],
  },
];
