import { Routes } from '@angular/router';
import { authGuard } from './auth/auth.guards';

export const routes: Routes = [
  { path: '', pathMatch: 'full', redirectTo: 'app' },
  {
    path: 'login',
    title: 'Log in · amasOn',
    loadComponent: () => import('./auth/login/login').then((m) => m.Login),
  },
  {
    // Management web (WEB-01): every page needs a logged-in employee.
    path: 'app',
    canActivate: [authGuard],
    loadChildren: () => import('./management/management.routes').then((m) => m.managementRoutes),
  },
  {
    // Client preview (WEB-00): public sample pages.
    path: 'preview',
    loadChildren: () => import('./preview/preview.routes').then((m) => m.previewRoutes),
  },
  { path: '**', redirectTo: 'app' },
];
