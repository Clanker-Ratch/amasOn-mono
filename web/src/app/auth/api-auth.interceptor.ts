import { HttpErrorResponse, HttpInterceptorFn, HttpRequest } from '@angular/common/http';
import { inject } from '@angular/core';
import { Router } from '@angular/router';
import { catchError, from, switchMap, throwError } from 'rxjs';
import { AUTH_URL, ApiSession } from './api-session';

/** Routes that work without an access token. */
const PUBLIC_AUTH_URLS = [`${AUTH_URL}/login`, `${AUTH_URL}/refresh`, `${AUTH_URL}/logout`];

/**
 * Sends the access token on every API request. When the API answers 401 the
 * token has expired: it renews it once with the refresh cookie and repeats
 * the request; if that also fails, the session is over and the user logs in
 * again, coming back to the same page.
 */
export const apiAuthInterceptor: HttpInterceptorFn = (request, next) => {
  if (!request.url.startsWith('/api/') || PUBLIC_AUTH_URLS.includes(request.url)) {
    return next(request);
  }
  const session = inject(ApiSession);
  const router = inject(Router);
  const send = () => next(withToken(request, session.accessToken()));

  return send().pipe(
    catchError((error: unknown) => {
      if (!(error instanceof HttpErrorResponse) || error.status !== 401) {
        return throwError(() => error);
      }
      return from(session.refresh()).pipe(
        switchMap((renewed) => {
          if (renewed) return send();
          // Only a session that existed expires; without one the guards
          // already send the visitor to the login page.
          if (session.user()) {
            session.clear();
            void router.navigate(['/login'], { queryParams: { returnUrl: router.url } });
          }
          return throwError(() => error);
        }),
      );
    }),
  );
};

function withToken(request: HttpRequest<unknown>, token: string | null): HttpRequest<unknown> {
  return token ? request.clone({ setHeaders: { Authorization: `Bearer ${token}` } }) : request;
}
