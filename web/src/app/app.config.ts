import { provideHttpClient, withInterceptors } from '@angular/common/http';
import {
  ApplicationConfig,
  inject,
  isDevMode,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from '@angular/core';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { provideServiceWorker } from '@angular/service-worker';
import { routes } from './app.routes';
import { apiAuthInterceptor } from './auth/api-auth.interceptor';
import { ApiAuthService } from './auth/api-auth.service';
import { AuthService } from './auth/auth.service';
import { ApiMailService } from './management/mail/api-mail.service';
import { MailService } from './management/mail/mail.service';
import { FakeTrustedContactsService } from './management/mail/fake-trusted-contacts.service';
import { TrustedContactsService } from './management/mail/trusted-contacts.service';
import { FakeShipmentsService } from './management/shipments/fake-shipments.service';
import { ShipmentsService } from './management/shipments/shipments.service';
import { ApiDocumentsService } from './management/documents/api-documents.service';
import { DocumentsService } from './management/documents/documents.service';

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes, withComponentInputBinding()),
    provideHttpClient(withInterceptors([apiAuthInterceptor])),
    { provide: AuthService, useExisting: ApiAuthService },
    // Before the first page opens, so a reload keeps the employee logged in.
    provideAppInitializer(() => inject(ApiAuthService).restore()),
    { provide: MailService, useClass: ApiMailService },
    // TODO(#26): switch to the API implementation when the trusted contacts API exists.
    { provide: TrustedContactsService, useClass: FakeTrustedContactsService },
    // TODO(#32, #33): switch to the API implementation when the shipments API exists.
    { provide: ShipmentsService, useClass: FakeShipmentsService },
    { provide: DocumentsService, useClass: ApiDocumentsService },
    // Makes the web installable as the driver app (APP-01). Off with `npm start`,
    // so the dev server always serves fresh files instead of a cached copy.
    provideServiceWorker('ngsw-worker.js', {
      enabled: !isDevMode(),
      registrationStrategy: 'registerWhenStable:30000',
    }),
  ],
};
