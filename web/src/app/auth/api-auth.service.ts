import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { apiCall, toApiError } from '../api/api-error';
import { AUTH_URL, ApiSession } from './api-session';
import { AuthService, CustomerRegistration, InvalidCredentialsError } from './auth.service';
import { SessionUser } from './session-user';

/** Login against the API (`/api/v1/auth`), as "Sessions and tokens" in the specification. */
@Injectable({ providedIn: 'root' })
export class ApiAuthService extends AuthService {
  private readonly http = inject(HttpClient);
  private readonly session = inject(ApiSession);

  readonly user = this.session.user;

  async login(email: string, password: string): Promise<SessionUser> {
    try {
      // `web` keeps the refresh token in an HttpOnly cookie, out of JavaScript's reach.
      const { access_token } = await firstValueFrom(
        this.http.post<{ access_token: string }>(`${AUTH_URL}/login`, {
          email,
          password,
          client: 'web',
        }),
      );
      this.session.setToken(access_token);
    } catch (error) {
      // The API answers 401 for a wrong email, a wrong password, an inactive
      // user and a locked account alike, so it does not tell which emails exist.
      if (error instanceof HttpErrorResponse && error.status === 401) {
        throw new InvalidCredentialsError();
      }
      throw toApiError(error);
    }
    return this.loadUser();
  }

  async register(details: CustomerRegistration): Promise<SessionUser> {
    await apiCall(this.http.post(`${AUTH_URL}/register`, details));
    return this.login(details.email, details.password);
  }

  /**
   * Runs when the web starts: the refresh cookie of an earlier visit keeps
   * the employee logged in after a reload. Without one, nobody is logged in
   * and the API is not called, so visitors get no 401 in the console.
   */
  async restore(): Promise<void> {
    if (!this.session.hasSession()) return;
    try {
      if (await this.session.refresh()) await this.loadUser();
    } catch {
      this.session.clear();
    }
  }

  async logout(): Promise<void> {
    try {
      await firstValueFrom(this.http.post(`${AUTH_URL}/logout`, null));
    } catch {
      // The access token is forgotten anyway and expires in 15 minutes.
    } finally {
      this.session.clear();
    }
  }

  async changePassword(current: string, next: string): Promise<void> {
    await apiCall(
      this.http.post(`${AUTH_URL}/password`, { current_password: current, new_password: next }),
    );
  }

  private async loadUser(): Promise<SessionUser> {
    try {
      const user = await firstValueFrom(this.http.get<SessionUser>(`${AUTH_URL}/me`));
      this.session.setUser(user);
      return user;
    } catch (error) {
      this.session.clear();
      throw toApiError(error);
    }
  }
}
