import { Routes } from '@angular/router';

export const sellerRoutes: Routes = [
  {
    path: '',
    title: $localize`Sellers · amaSón`,
    loadComponent: () => import('./sellers-page').then((m) => m.SellersPage),
  },
  {
    path: ':id',
    title: $localize`Seller agreement · amaSón`,
    loadComponent: () => import('./detail/agreement-detail').then((m) => m.AgreementDetailPage),
  },
];
