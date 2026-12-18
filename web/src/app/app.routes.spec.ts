import { Route } from '@angular/router';
import { authGuard } from './auth/auth.guards';
import { routes } from './app.routes';

function route(path: string): Route {
  const found = routes.find((candidate) => candidate.path === path);
  if (!found) throw new Error(`No route ${path}`);
  return found;
}

/** Every route and child route, with the guards it inherits from its parents. */
function flatten(list: Route[], guarded = false): { route: Route; guarded: boolean }[] {
  return list.flatMap((entry) => {
    const isGuarded = guarded || (entry.canActivate?.includes(authGuard) ?? false);
    return [{ route: entry, guarded: isGuarded }, ...flatten(entry.children ?? [], isGuarded)];
  });
}

describe('app routes', () => {
  it('asks for a session on every private area', () => {
    for (const path of [
      'account',
      'app',
      'driver',
      'pickup-point',
      'seller',
      'send',
      'collaborate',
    ]) {
      expect(route(path).canActivate, path).toContain(authGuard);
    }
  });

  it('keeps the public pages open to visitors', () => {
    for (const path of ['login', 'register', 'pickup-points', 'store', 'preview']) {
      expect(route(path).canActivate, path).toBeUndefined();
    }
  });

  it('guards every page under the seller panel and the send flow', () => {
    for (const area of ['seller', 'send']) {
      const children = route(area).children ?? [];
      expect(children.length, area).toBeGreaterThan(0);
      for (const { guarded } of flatten([route(area)])) expect(guarded, area).toBe(true);
    }
  });

  it('sends unknown addresses to the landing redirect, not to an error page', () => {
    const fallback = route('**');
    expect(fallback.redirectTo).toBeDefined();
    expect(route('').redirectTo).toBe(fallback.redirectTo);
  });

  it('sends the old customer address to the account page', () => {
    expect(route('customer').redirectTo).toBe('account');
  });

  it('loads every lazy page', async () => {
    const lazy = flatten(routes).filter(
      ({ route: entry }) => entry.loadComponent || entry.loadChildren,
    );
    expect(lazy.length).toBeGreaterThan(15);
    for (const { route: entry } of lazy) {
      const loaded = await (entry.loadComponent ?? entry.loadChildren)!();
      expect(loaded, entry.path).toBeTruthy();
    }
  });
});
