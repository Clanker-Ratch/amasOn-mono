import { Type } from '@angular/core';
import { Routes } from '@angular/router';

/** One section of the management web: a menu entry and its page. */
export interface Section {
  readonly path: string;
  readonly label: string;
  /** Permission code the user needs to see and open it. */
  readonly permission: string;
  /** A one-page section. */
  readonly loadComponent?: () => Promise<Type<unknown>>;
  /** A section with several pages. */
  readonly loadChildren?: () => Promise<Routes>;
}

const placeholder = () =>
  import('./section-placeholder/section-placeholder').then((m) => m.SectionPlaceholder);

/**
 * Every section of the management web. The menu and the routes are built
 * from this list, so a feature is added or removed by its entry alone.
 * Each issue replaces the placeholder with its own page.
 */
export const SECTIONS: readonly Section[] = [
  {
    path: 'mail',
    label: 'Mail',
    permission: 'mail.read',
    loadChildren: () => import('./mail/mail.routes').then((m) => m.mailRoutes),
  },
  {
    path: 'tracking',
    label: 'Live map',
    permission: 'tracking.view',
    loadComponent: () => import('./tracking/tracking-map').then((m) => m.TrackingMap),
  },
  {
    path: 'shipments',
    label: 'Shipments',
    permission: 'shipments.view',
    loadChildren: () => import('./shipments/shipments.routes').then((m) => m.shipmentRoutes),
  },
  {
    path: 'documents',
    label: 'Documents',
    permission: 'documents.view',
    loadComponent: () => import('./documents/documents').then((m) => m.Documents),
  },
  {
    path: 'master-data',
    label: 'Customers and suppliers',
    permission: 'master-data.view',
    loadComponent: placeholder,
  },
  { path: 'fleet', label: 'Fleet', permission: 'fleet.view', loadComponent: placeholder },
  {
    path: 'audit-log',
    label: 'Audit log',
    permission: 'audit-log.view',
    loadComponent: placeholder,
  },
];
