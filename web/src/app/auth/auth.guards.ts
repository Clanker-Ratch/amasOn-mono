import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { AuthService } from './auth.service';

/** Sends a visitor without a session to the login page, then back. */
export const authGuard: CanActivateFn = (_route, state) => {
  if (inject(AuthService).user()) {
    return true;
  }
  return inject(Router).createUrlTree(['/login'], { queryParams: { returnUrl: state.url } });
};

/**
 * Lets the route open only with the given permission. The menu hides what
 * the user cannot open; this also stops a typed URL. The API checks again.
 */
export function permissionGuard(permission: string): CanActivateFn {
  return () =>
    inject(AuthService).hasPermission(permission) || inject(Router).createUrlTree(['/app']);
}
