import { HttpBackend, HttpClient } from '@angular/common/http';
import { Injectable, inject, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { SessionUser } from './session-user';

export const AUTH_URL = '/api/v1/auth';

/**
 * Marks that this browser logged in and has not logged out. It holds no
 * token: the refresh cookie is HttpOnly, so this is the only way to know
 * whether asking for a refresh on start can work at all.
 */
const SESSION_MARK = 'amason.session';

/**
 * The API session of the web, as "Sessions and tokens" in the specification
 * describes it: the access token lives only in memory, never in storage, and
 * the refresh token stays in an HttpOnly cookie that JavaScript cannot read.
 */
@Injectable({ providedIn: 'root' })
export class ApiSession {
  // Without interceptors, so the refresh call never triggers another refresh.
  private readonly http = new HttpClient(inject(HttpBackend));
  private readonly current = signal<SessionUser | null>(null);
  private token: string | null = null;
  private refreshing: Promise<boolean> | null = null;

  /** The logged-in employee, from `GET /auth/me`. */
  readonly user = this.current.asReadonly();

  accessToken(): string | null {
    return this.token;
  }

  /** True when an earlier login in this browser may still have a refresh cookie. */
  hasSession(): boolean {
    return localStorage.getItem(SESSION_MARK) === '1';
  }

  setToken(token: string): void {
    this.token = token;
    localStorage.setItem(SESSION_MARK, '1');
  }

  setUser(user: SessionUser): void {
    this.current.set(user);
  }

  clear(): void {
    this.token = null;
    this.current.set(null);
    localStorage.removeItem(SESSION_MARK);
  }

  /**
   * Asks for a new access token with the refresh cookie. Requests that fail
   * at the same time share one call. Resolves false when the session is over.
   */
  refresh(): Promise<boolean> {
    this.refreshing ??= firstValueFrom(
      this.http.post<{ access_token: string }>(`${AUTH_URL}/refresh`, null),
    )
      .then(({ access_token }) => {
        this.token = access_token;
        return true;
      })
      .catch(() => {
        localStorage.removeItem(SESSION_MARK);
        return false;
      })
      .finally(() => (this.refreshing = null));
    return this.refreshing;
  }
}
