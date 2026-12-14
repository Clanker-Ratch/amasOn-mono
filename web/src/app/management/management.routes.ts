import { Routes } from '@angular/router';
import { permissionGuard } from '../auth/auth.guards';
import { ManagementLayout } from './management-layout';
import { SECTIONS } from './sections';

export const managementRoutes: Routes = [
  {
    path: '',
    component: ManagementLayout,
    children: [
      {
        path: '',
        pathMatch: 'full',
        title: 'Home · amasOn',
        loadComponent: () => import('./home/home').then((m) => m.Home),
      },
      ...SECTIONS.map((section) => ({
        path: section.path,
        title: `${section.label} · amasOn`,
        data: { label: section.label },
        canActivate: [permissionGuard(section.permission)],
        loadComponent: section.loadComponent,
        loadChildren: section.loadChildren,
      })),
    ],
  },
];
