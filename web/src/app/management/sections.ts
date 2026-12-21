import { Type } from '@angular/core';
import { Routes } from '@angular/router';
import { Access } from '../auth/auth.service';

/**
 * The areas that group the sections in the side menu (PO decision, #403).
 * Sales is part of administration, not an area of its own (PO).
 */
export type Area = 'logistics' | 'administration';

/** One section of the management web: a menu entry or a tab, and its page. */
export interface Section {
  readonly path: string;
  readonly label: string;
  /**
   * Who sees and opens it, with the codes of the permission catalogue. A list
   * lets in anyone who meets one of its rules, for a page that joins two.
   */
  readonly access: Access | readonly Access[];
  /** The side menu entry it is a tab of; without one it is an entry itself. */
  readonly area?: Area;
  /** Reachable by its URL but out of the menu. */
  readonly hidden?: true;
  /** A one-page section. */
  readonly loadComponent?: () => Promise<Type<unknown>>;
  /** A section with several pages. */
  readonly loadChildren?: () => Promise<Routes>;
}

/** The side menu entries that group sections as tabs, in menu order. */
export const AREAS: readonly { readonly area: Area; readonly label: string }[] = [
  { area: 'logistics', label: 'Logistics' },
  { area: 'administration', label: 'Administration' },
];

/**
 * Every section of the management web. The menu, the tabs and the routes are
 * built from this list, so a feature is added or removed by its entry alone.
 * The order is the order of the menu and of the tabs inside each area.
 */
export const SECTIONS: readonly Section[] = [
  {
    path: 'mail',
    label: 'Mail',
    access: {},
    loadChildren: () => import('./mail/mail.routes').then((m) => m.mailRoutes),
  },
  {
    path: 'documents',
    label: 'Documents',
    access: {},
    loadComponent: () => import('./documents/documents').then((m) => m.Documents),
  },
  {
    path: 'shipments',
    label: 'Shipments',
    area: 'logistics',
    access: { permission: 'shipments.manage' },
    loadChildren: () => import('./shipments/shipments.routes').then((m) => m.shipmentRoutes),
  },
  {
    // Warehouse scan, today's routes and vehicles (RUT-04), for logistics.
    path: 'routes',
    label: 'Routes',
    area: 'logistics',
    access: { permission: 'shipments.manage' },
    loadChildren: () =>
      import('./delivery-routes/delivery-routes.routes').then((m) => m.deliveryRoutes),
  },
  {
    path: 'tracking',
    label: 'Map',
    area: 'logistics',
    access: { permission: 'tracking.view' },
    loadComponent: () => import('./tracking/tracking-map').then((m) => m.TrackingMap),
  },
  {
    // Outside drivers and pickup points (COL-01) with the pickup points
    // (WEB-05) on one page: each part needs its own permission.
    path: 'collaborators',
    label: 'Drivers and points',
    area: 'logistics',
    access: [{ permission: 'logistics.collaborators.approve' }, { permission: 'settings.manage' }],
    loadComponent: () =>
      import('./collaborators/drivers-and-points').then((m) => m.DriversAndPoints),
  },
  {
    // Manual orders (PED-03): sales and administration place a customer's order.
    path: 'orders',
    label: 'Orders',
    area: 'administration',
    access: { permission: 'orders.manage' },
    loadComponent: () => import('./orders/orders').then((m) => m.Orders),
  },
  {
    // The administration department issues them (PO decision); the administrator too.
    path: 'billing',
    label: 'Invoices',
    area: 'administration',
    access: { permission: 'billing.issue' },
    loadComponent: () => import('./billing/billing').then((m) => m.Billing),
  },
  {
    // One invoice for several delivery notes of a customer, and the invoice list (PED-02).
    path: 'invoices',
    label: 'Invoice list',
    area: 'administration',
    access: { permission: 'billing.issue' },
    loadComponent: () => import('./invoices/invoices').then((m) => m.Invoices),
  },
  {
    // Agreements with marketplace sellers (MKT-05) and the supervision of
    // their products (MKT-06), for administration.
    path: 'sellers',
    label: 'Sellers',
    area: 'administration',
    access: { permission: 'marketplace.agreements.manage' },
    loadChildren: () => import('./sellers/sellers.routes').then((m) => m.sellerRoutes),
  },
  {
    path: 'payouts',
    label: 'Payouts',
    area: 'administration',
    access: { permission: 'payouts.manage' },
    loadComponent: () => import('./payouts/payouts').then((m) => m.Payouts),
  },
  {
    // Orders report (INF-04): the same permission as the orders API.
    path: 'reports',
    label: 'Reports',
    area: 'administration',
    access: { permission: 'orders.manage' },
    loadComponent: () => import('./reports/reports').then((m) => m.Reports),
  },
  {
    // Users and permissions (USR-07): the administrator and heads of department.
    path: 'users',
    label: 'Users',
    area: 'administration',
    access: { departmentHead: true },
    loadComponent: () => import('./users/users').then((m) => m.Users),
  },
  {
    path: 'roles',
    label: 'Roles',
    area: 'administration',
    access: { admin: true },
    loadComponent: () => import('./roles/roles').then((m) => m.Roles),
  },
  {
    // Who can do what in files and mail, per role or person (#558).
    path: 'access-rules',
    label: 'Access rules',
    area: 'administration',
    access: { admin: true },
    loadComponent: () => import('./access-rules/access-rules').then((m) => m.AccessRulesPage),
  },
  {
    // Outside addresses mail may be exchanged with (#552): the administrator
    // decides for the whole company.
    path: 'mail-allowlist',
    label: 'Mail allowlist',
    area: 'administration',
    access: { admin: true },
    loadComponent: () => import('./mail-allowlist/mail-allowlist').then((m) => m.MailAllowlist),
  },
  {
    // Only the administrator reads the log (PO decision, AUD-05).
    path: 'audit-log',
    label: 'Log',
    area: 'administration',
    access: { admin: true },
    loadComponent: () => import('./audit-log/audit-log').then((m) => m.AuditLog),
  },
  {
    // Health of the services and their events (ADR 0009): the administrator.
    path: 'monitoring',
    label: 'Monitoring',
    area: 'administration',
    access: { admin: true },
    loadComponent: () => import('./monitoring/monitoring').then((m) => m.Monitoring),
  },
  {
    // Master data (WEB-05). Out of the menu (PO): customers are the people
    // who order, and an order picks its customer itself.
    path: 'customers',
    label: 'Customers',
    hidden: true,
    access: { permission: 'customers.manage' },
    loadComponent: () => import('./master-data/pages').then((m) => m.CustomersPage),
  },
  {
    // The old pages of the two that are now joined, kept so their URLs work.
    path: 'marketplace',
    label: 'Marketplace',
    hidden: true,
    access: { permission: 'marketplace.agreements.manage' },
    loadComponent: () => import('./marketplace/marketplace').then((m) => m.Marketplace),
  },
  {
    path: 'pickup-points',
    label: 'Pickup points',
    hidden: true,
    access: { permission: 'settings.manage' },
    loadComponent: () => import('./master-data/pages').then((m) => m.PickupPointsPage),
  },
];
