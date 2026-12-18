import { Type } from '@angular/core';
import { Routes } from '@angular/router';
import { Access } from '../auth/auth.service';

/** One section of the management web: a menu entry and its page. */
export interface Section {
  readonly path: string;
  readonly label: string;
  /** Who sees and opens it, with the codes of the permission catalogue. */
  readonly access: Access;
  /** A one-page section. */
  readonly loadComponent?: () => Promise<Type<unknown>>;
  /** A section with several pages. */
  readonly loadChildren?: () => Promise<Routes>;
}

/**
 * Every section of the management web. The menu and the routes are built
 * from this list, so a feature is added or removed by its entry alone.
 */
export const SECTIONS: readonly Section[] = [
  {
    path: 'mail',
    label: 'Mail',
    access: {},
    loadChildren: () => import('./mail/mail.routes').then((m) => m.mailRoutes),
  },
  {
    path: 'tracking',
    label: 'Live map',
    access: { permission: 'tracking.view' },
    loadComponent: () => import('./tracking/tracking-map').then((m) => m.TrackingMap),
  },
  {
    path: 'shipments',
    label: 'Shipments',
    access: { permission: 'shipments.manage' },
    loadChildren: () => import('./shipments/shipments.routes').then((m) => m.shipmentRoutes),
  },
  {
    // Warehouse scan, today's routes and vehicles (RUT-04), for logistics.
    path: 'routes',
    label: 'Routes',
    access: { permission: 'shipments.manage' },
    loadChildren: () =>
      import('./delivery-routes/delivery-routes.routes').then((m) => m.deliveryRoutes),
  },
  {
    // Outside drivers and pickup points (COL-01), for the logistics manager.
    path: 'collaborators',
    label: 'Collaborators',
    access: { permission: 'logistics.collaborators.approve' },
    loadComponent: () => import('./collaborators/collaborators').then((m) => m.Collaborators),
  },
  {
    path: 'documents',
    label: 'Documents',
    access: {},
    loadComponent: () => import('./documents/documents').then((m) => m.Documents),
  },
  {
    // Master data (WEB-05); vehicles are in Routes › Vehicles.
    path: 'customers',
    label: 'Customers',
    access: { permission: 'customers.manage' },
    loadComponent: () => import('./master-data/pages').then((m) => m.CustomersPage),
  },
  {
    path: 'pickup-points',
    label: 'Pickup points',
    access: { permission: 'settings.manage' },
    loadComponent: () => import('./master-data/pages').then((m) => m.PickupPointsPage),
  },
  {
    // Users and permissions (USR-07): the administrator and heads of department.
    path: 'users',
    label: 'Users',
    access: { departmentHead: true },
    loadComponent: () => import('./users/users').then((m) => m.Users),
  },
  {
    path: 'billing',
    label: 'Delivery notes and invoices',
    // The administration department issues them (PO decision); the administrator too.
    access: { permission: 'billing.issue' },
    loadComponent: () => import('./billing/billing').then((m) => m.Billing),
  },
  {
    // Agreements with marketplace sellers (MKT-05), for administration.
    path: 'sellers',
    label: 'Sellers',
    access: { permission: 'marketplace.agreements.manage' },
    loadChildren: () => import('./sellers/sellers.routes').then((m) => m.sellerRoutes),
  },
  {
    // Marketplace supervision (MKT-06): administration manages sellers.
    path: 'marketplace',
    label: 'Marketplace',
    access: { permission: 'marketplace.agreements.manage' },
    loadComponent: () => import('./marketplace/marketplace').then((m) => m.Marketplace),
  },
  {
    path: 'payouts',
    label: 'Seller payouts',
    access: { permission: 'payouts.manage' },
    loadComponent: () => import('./payouts/payouts').then((m) => m.Payouts),
  },
  {
    // Manual orders (PED-03): sales and administration place a customer's order.
    path: 'orders',
    label: 'Orders',
    access: { permission: 'orders.manage' },
    loadComponent: () => import('./orders/orders').then((m) => m.Orders),
  },
  {
    // Orders report (INF-04): the same permission as the orders API.
    path: 'reports',
    label: 'Reports',
    access: { permission: 'orders.manage' },
    loadComponent: () => import('./reports/reports').then((m) => m.Reports),
  },
  {
    // Only the administrator reads the log (PO decision, AUD-05).
    path: 'audit-log',
    label: 'Audit log',
    access: { admin: true },
    loadComponent: () => import('./audit-log/audit-log').then((m) => m.AuditLog),
  },
];
