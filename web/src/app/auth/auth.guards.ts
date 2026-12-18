import { inject } from '@angular/core';
import { CanActivateFn, RedirectFunction, Router } from '@angular/router';
import { Access, AuthService } from './auth.service';
import { homeUrl } from './home-url';

/** Sends a visitor without a session to the login page, then back. */
export const authGuard: CanActivateFn = (_route, state) => {
  if (inject(AuthService).user()) {
    return true;
  }
  return inject(Router).createUrlTree(['/login'], { queryParams: { returnUrl: state.url } });
};

/**
 * Lets only employees and the administrator into the management web. A
 * customer or a collaborator who types its URL, or follows a link to it, goes
 * to their own view instead (PO). The API refuses them too.
 */
export const employeeGuard: CanActivateFn = () => {
  const user = inject(AuthService).user();
  if (!user) return inject(Router).createUrlTree(['/login']);
  return user.type === 'employee' || user.type === 'admin'
    ? true
    : inject(Router).parseUrl(homeUrl(user));
};

/**
 * Lets the route open only when the user meets the rule, or one of the rules
 * of a list. The menu hides what the user cannot open; this also stops a
 * typed URL. The API checks again.
 */
export function accessGuard(access: Access | readonly Access[]): CanActivateFn {
  return () => inject(AuthService).allowsAny(access) || inject(Router).createUrlTree(['/app']);
}

/** Lets the route open only with the given permission code. */
export function permissionGuard(permission: string): CanActivateFn {
  return accessGuard({ permission });
}

/**
 * Where the root and unknown URLs go: the view of the logged-in account, or
 * the public store for a visitor, since the catalogue needs no account. The
 * installed PWA starts at the root, so each account type lands on its own view
 * (PWA-01); employees open the login page directly.
 */
export const homeRedirect: RedirectFunction = () => {
  const user = inject(AuthService).user();
  return user ? homeUrl(user) : '/store';
};
