import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { Access, AuthService } from './auth.service';

/** Sends a visitor without a session to the login page, then back. */
export const authGuard: CanActivateFn = (_route, state) => {
  if (inject(AuthService).user()) {
    return true;
  }
  return inject(Router).createUrlTree(['/login'], { queryParams: { returnUrl: state.url } });
};

/**
 * Lets the route open only when the user meets the rule. The menu hides what
 * the user cannot open; this also stops a typed URL. The API checks again.
 */
export function accessGuard(access: Access): CanActivateFn {
  return () => inject(AuthService).allows(access) || inject(Router).createUrlTree(['/app']);
}

/** Lets the route open only with the given permission code. */
export function permissionGuard(permission: string): CanActivateFn {
  return accessGuard({ permission });
}
