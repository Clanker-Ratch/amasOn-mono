import { ApplicationConfig, provideBrowserGlobalErrorListeners } from '@angular/core';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { routes } from './app.routes';
import { AuthService } from './auth/auth.service';
import { FakeAuthService } from './auth/fake-auth.service';
import { FakeMailService } from './management/mail/fake-mail.service';
import { MailService } from './management/mail/mail.service';

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes, withComponentInputBinding()),
    // TODO(#14): switch to the API implementation when the login exists.
    { provide: AuthService, useClass: FakeAuthService },
    // TODO(#17): switch to the API implementation when the mail API is merged.
    { provide: MailService, useClass: FakeMailService },
  ],
};
