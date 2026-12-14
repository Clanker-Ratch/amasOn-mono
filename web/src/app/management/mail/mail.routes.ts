import { Routes } from '@angular/router';
import { permissionGuard } from '../../auth/auth.guards';
import { REVIEW_CONTACTS_PERMISSION } from './trusted-contacts.service';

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
    path: 'new-external',
    title: 'New external email · amasOn',
    loadComponent: () => import('./external/external-compose').then((m) => m.ExternalCompose),
  },
  {
    path: 'contacts',
    title: 'Contact requests · amasOn',
    canActivate: [permissionGuard(REVIEW_CONTACTS_PERMISSION)],
    loadComponent: () => import('./contacts/contact-requests').then((m) => m.ContactRequests),
  },
  {
    path: ':id',
    title: 'Message · amasOn',
    loadComponent: () => import('./message/message-view').then((m) => m.MessageView),
  },
];
