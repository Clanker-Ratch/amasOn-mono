import { Type } from '@angular/core';

/** One section of the management web: a menu entry and its page. */
export interface Section {
  readonly path: string;
  readonly label: string;
  /** Permission code the user needs to see and open it. */
  readonly permission: string;
  readonly loadComponent: () => Promise<Type<unknown>>;
}

const placeholder = () =>
  import('./section-placeholder/section-placeholder').then((m) => m.SectionPlaceholder);

/**
 * Every section of the management web. The menu and the routes are built
 * from this list, so a feature is added or removed by its entry alone.
 * Each issue replaces the placeholder with its own page.
 */
export const SECTIONS: readonly Section[] = [
  { path: 'mail', label: 'Mail', permission: 'mail.read', loadComponent: placeholder }, // WEB-02
  { path: 'tracking', label: 'Live map', permission: 'tracking.view', loadComponent: placeholder }, // TRK-01
  {
    path: 'shipments',
    label: 'Shipments',
    permission: 'shipments.view',
    loadComponent: placeholder,
  },
  {
    path: 'documents',
    label: 'Documents',
    permission: 'documents.view',
    loadComponent: placeholder,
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
