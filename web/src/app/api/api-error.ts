import { HttpErrorResponse } from '@angular/common/http';
import { Observable, firstValueFrom } from 'rxjs';
import { API_ERROR_MESSAGES } from './api-error-messages';

/**
 * An error the API answered with its common body, `{"code", "message"}`
 * (ADR 0004). Components show `message` to the user and may switch on `code`.
 */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

/**
 * Turns a failed request into an `ApiError` when the API sent the common
 * error body. Anything else (no connection, a proxy page) is returned as is.
 */
export function toApiError(error: unknown): unknown {
  if (!(error instanceof HttpErrorResponse)) return error;
  const body: unknown = error.error;
  if (typeof body === 'object' && body !== null) {
    const { code, message } = body as Record<string, unknown>;
    if (typeof code === 'string' && typeof message === 'string') {
      return new ApiError(error.status, code, message);
    }
  }
  return error;
}

/**
 * Why the API refused the request, in the user's language when its code has a
 * translation, so the user sees why it failed.
 */
export function errorMessage(error: unknown, fallback: string): string {
  return error instanceof ApiError ? (API_ERROR_MESSAGES[error.code] ?? error.message) : fallback;
}

/** Runs one request and turns its failure into an `ApiError` when it can. */
export async function apiCall<T>(call: Observable<T>): Promise<T> {
  try {
    return await firstValueFrom(call);
  } catch (error) {
    throw toApiError(error);
  }
}

/** Whether the request failed with this HTTP status. */
export function hasStatus(error: unknown, status: number): boolean {
  return (
    (error instanceof ApiError || error instanceof HttpErrorResponse) && error.status === status
  );
}
