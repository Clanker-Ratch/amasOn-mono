import { Routes } from '@angular/router';

export const mailRoutes: Routes = [
  {
    path: '',
    title: 'Mail · amaSón',
    loadComponent: () => import('./inbox/inbox').then((m) => m.Inbox),
  },
  {
    path: 'new',
    title: 'New message · amaSón',
    loadComponent: () => import('./compose/compose').then((m) => m.Compose),
  },
  {
    path: 'new-external',
    title: 'New external email · amaSón',
    loadComponent: () => import('./external/external-compose').then((m) => m.ExternalCompose),
  },
  {
    path: ':id',
    title: 'Message · amaSón',
    loadComponent: () => import('./message/message-view').then((m) => m.MessageView),
  },
];
