import { Routes } from '@angular/router';

export const mailRoutes: Routes = [
  {
    path: '',
    title: 'Mail · amasOn',
    loadComponent: () => import('./inbox/inbox').then((m) => m.Inbox),
  },
  {
    path: 'new',
    title: 'New message · amasOn',
    loadComponent: () => import('./compose/compose').then((m) => m.Compose),
  },
  {
    path: ':id',
    title: 'Message · amasOn',
    loadComponent: () => import('./message/message-view').then((m) => m.MessageView),
  },
];
