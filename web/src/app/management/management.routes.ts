import { Routes } from '@angular/router';
import { accessGuard } from '../auth/auth.guards';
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
        title: $localize`Home · amaSón`,
        loadComponent: () => import('./home/home').then((m) => m.Home),
      },
      ...SECTIONS.map((section) => ({
        path: section.path,
        title: `${section.label} · amaSón`,
        data: { label: section.label },
        canActivate: [accessGuard(section.access)],
        loadComponent: section.loadComponent,
        loadChildren: section.loadChildren,
      })),
    ],
  },
];
