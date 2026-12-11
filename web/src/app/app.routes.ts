import { Routes } from '@angular/router';

// WEB-00 client preview. The management web (WEB-01) adds its own routes next to these.
export const routes: Routes = [
  { path: '', pathMatch: 'full', redirectTo: 'send' },
  {
    path: 'send',
    title: 'Send a parcel · amasOn',
    loadComponent: () =>
      import('./preview/send-shipment/send-shipment').then((m) => m.SendShipment),
  },
  {
    path: 'track',
    title: 'Track a parcel · amasOn',
    loadComponent: () =>
      import('./preview/track-shipment/track-shipment').then((m) => m.TrackShipment),
  },
  {
    path: 'driver',
    title: 'Driver view · amasOn',
    loadComponent: () => import('./preview/driver-route/driver-route').then((m) => m.DriverRoute),
  },
  { path: '**', redirectTo: 'send' },
];
