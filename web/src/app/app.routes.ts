import { Routes } from '@angular/router';
import { authGuard, employeeGuard, homeRedirect } from './auth/auth.guards';

export const routes: Routes = [
  // The installed PWA starts here: each account lands on its view (PWA-01).
  { path: '', pathMatch: 'full', redirectTo: homeRedirect },
  {
    path: 'login',
    title: $localize`Log in · amaSón`,
    loadComponent: () => import('./auth/login/login').then((m) => m.Login),
  },
  {
    path: 'register',
    title: $localize`Create account · amaSón`,
    loadComponent: () => import('./auth/register/register').then((m) => m.Register),
  },
  {
    path: 'password',
    title: $localize`Change password · amaSón`,
    canActivate: [authGuard],
    loadComponent: () =>
      import('./auth/change-password/change-password').then((m) => m.ChangePassword),
  },
  {
    // Customer account area (PUB-03).
    path: 'account',
    title: $localize`My account · amaSón`,
    canActivate: [authGuard],
    loadComponent: () => import('./account/account').then((m) => m.Account),
  },
  {
    // Management web (WEB-01): only employees and the administrator.
    path: 'app',
    canActivate: [authGuard, employeeGuard],
    loadChildren: () => import('./management/management.routes').then((m) => m.managementRoutes),
  },
  {
    // Driver app (APP-01). Any logged-in account can open it, but the API
    // only gives a route to drivers.
    path: 'driver',
    title: $localize`Today's route · amaSón`,
    canActivate: [authGuard],
    loadComponent: () => import('./driver/driver-home').then((m) => m.DriverHome),
  },
  {
    // Pickup point view (PTO-03). Any logged-in user can open it, but the API
    // only answers the user of an active pickup point.
    path: 'pickup-point',
    title: $localize`Pickup point · amaSón`,
    canActivate: [authGuard],
    loadComponent: () => import('./pickup-point/pickup-point-home').then((m) => m.PickupPointHome),
  },
  {
    // Seller panel (PWA-01, SEL-01): where a seller lands. The API checks the
    // seller and its agreement on every request.
    path: 'seller',
    title: $localize`Seller panel · amaSón`,
    canActivate: [authGuard],
    loadComponent: () => import('./seller/seller-layout').then((m) => m.SellerLayout),
    children: [
      {
        path: '',
        loadComponent: () => import('./seller/seller-products').then((m) => m.SellerProducts),
      },
      {
        path: 'sales',
        loadComponent: () => import('./seller/seller-sales').then((m) => m.SellerSales),
      },
      {
        path: 'payouts',
        loadComponent: () => import('./seller/seller-payouts').then((m) => m.SellerPayouts),
      },
      {
        path: 'agreement',
        loadComponent: () => import('./seller/seller-agreement').then((m) => m.SellerAgreement),
      },
    ],
  },
  // Customer area of ADR 0009: the account page (PUB-03) already is it.
  { path: 'customer', redirectTo: 'account' },
  {
    // Public map of the pickup points (PUB-02): no account needed.
    path: 'pickup-points',
    title: $localize`Pickup points · amaSón`,
    loadComponent: () =>
      import('./public/pickup-points/pickup-points-map').then((m) => m.PickupPointsMap),
  },
  {
    // Store home, catalogue and product page (PUB-05): no account needed.
    path: 'store',
    children: [
      {
        path: '',
        title: $localize`Store · amaSón`,
        loadComponent: () => import('./public/store/store-home').then((m) => m.StoreHome),
      },
      {
        path: 'catalogue',
        title: $localize`Catalogue · amaSón`,
        loadComponent: () => import('./public/store/store-catalogue').then((m) => m.StoreCatalogue),
      },
      {
        path: 'products/:id',
        title: $localize`Product · amaSón`,
        loadComponent: () => import('./public/store/product-page').then((m) => m.ProductPage),
      },
      {
        // The cart needs no login; placing the order does (PUB-07).
        path: 'cart',
        title: $localize`Cart · amaSón`,
        loadComponent: () => import('./public/store/cart-page').then((m) => m.CartPage),
      },
      {
        path: 'orders/:id',
        title: $localize`:@@storeOrderReceiptTitle:Order receipt · amaSón`,
        canActivate: [authGuard],
        loadComponent: () =>
          import('./public/store/order-receipt').then((m) => m.StoreOrderReceipt),
      },
    ],
  },
  {
    // Send a parcel (PUB-08): needs a customer account (PO, December 17).
    path: 'send',
    canActivate: [authGuard],
    children: [
      {
        path: '',
        title: $localize`Send a parcel · amaSón`,
        loadComponent: () => import('./public/send-parcel/send-parcel').then((m) => m.SendParcel),
      },
      {
        path: ':code',
        title: $localize`Receipt · amaSón`,
        loadComponent: () =>
          import('./public/send-parcel/parcel-receipt').then((m) => m.ParcelReceipt),
      },
    ],
  },
  {
    // Become a collaborator (PUB-09): a customer applies and sees their applications.
    path: 'collaborate',
    title: $localize`Become a collaborator · amaSón`,
    canActivate: [authGuard],
    loadComponent: () =>
      import('./public/collaborate/become-collaborator').then((m) => m.BecomeCollaborator),
  },
  {
    // Help (#509): the FAQ for everyone; opening a ticket needs an account.
    path: 'help',
    title: $localize`Help · amaSón`,
    loadComponent: () => import('./public/help/help-page').then((m) => m.HelpPage),
  },
  {
    // Legal pages linked from the store footer.
    path: 'legal',
    title: $localize`Legal notice · amaSón`,
    loadComponent: () => import('./public/legal/legal-notice').then((m) => m.LegalNotice),
  },
  {
    path: 'privacy',
    title: $localize`Privacy · amaSón`,
    loadComponent: () => import('./public/legal/privacy-policy').then((m) => m.PrivacyPolicy),
  },
  {
    path: 'cookies',
    title: $localize`Cookies · amaSón`,
    loadComponent: () => import('./public/legal/cookie-policy').then((m) => m.CookiePolicy),
  },
  { path: '**', redirectTo: homeRedirect },
];
