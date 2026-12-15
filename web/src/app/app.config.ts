import { ApplicationConfig, isDevMode, provideBrowserGlobalErrorListeners } from '@angular/core';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { provideServiceWorker } from '@angular/service-worker';
import { routes } from './app.routes';
import { AuthService } from './auth/auth.service';
import { FakeAuthService } from './auth/fake-auth.service';
import { FakeMailService } from './management/mail/fake-mail.service';
import { MailService } from './management/mail/mail.service';
import { FakeTrustedContactsService } from './management/mail/fake-trusted-contacts.service';
import { TrustedContactsService } from './management/mail/trusted-contacts.service';
import { FakeShipmentsService } from './management/shipments/fake-shipments.service';
import { ShipmentsService } from './management/shipments/shipments.service';
import { DocumentsService } from './management/documents/documents.service';
import { FakePickupPointsService } from './public/pickup-points/fake-pickup-points.service';
import { PickupPointsService } from './public/pickup-points/pickup-points.service';
import { FakeDocumentsService } from './management/documents/fake-documents.service';

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes, withComponentInputBinding()),
    // TODO(#14): switch to the API implementation when the login exists.
    { provide: AuthService, useClass: FakeAuthService },
    // TODO(#17): switch to the API implementation when the mail API is merged.
    { provide: MailService, useClass: FakeMailService },
    // TODO(#26): switch to the API implementation when the trusted contacts API exists.
    { provide: TrustedContactsService, useClass: FakeTrustedContactsService },
    // TODO(#32, #33): switch to the API implementation when the shipments API exists.
    { provide: ShipmentsService, useClass: FakeShipmentsService },
    // TODO(#29): switch to the API implementation when the documents API exists.
    { provide: DocumentsService, useClass: FakeDocumentsService },
    // TODO: switch to the API implementation once GET /api/v1/public/pickup-points exists.
    { provide: PickupPointsService, useClass: FakePickupPointsService },
    // Makes the web installable as the driver app (APP-01). Off with `npm start`,
    // so the dev server always serves fresh files instead of a cached copy.
    provideServiceWorker('ngsw-worker.js', {
      enabled: !isDevMode(),
      registrationStrategy: 'registerWhenStable:30000',
    }),
  ],
};
