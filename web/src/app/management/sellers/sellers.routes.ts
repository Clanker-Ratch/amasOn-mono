import { Routes } from '@angular/router';

export const sellerRoutes: Routes = [
  {
    path: '',
    title: 'Sellers · amaSón',
    loadComponent: () => import('./sellers-page').then((m) => m.SellersPage),
  },
  {
    path: ':id',
    title: 'Seller agreement · amaSón',
    loadComponent: () => import('./detail/agreement-detail').then((m) => m.AgreementDetailPage),
  },
];
