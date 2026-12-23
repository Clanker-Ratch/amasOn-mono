import { HttpErrorResponse } from '@angular/common/http';
import { Observable, firstValueFrom } from 'rxjs';
import {
  API_ERROR_MESSAGES,
  INVALID_REQUEST_FALLBACK,
  INVALID_REQUEST_MESSAGES,
  INVALID_REQUEST_PATTERNS,
} from './api-error-messages';

/**
 * An error the API answered with its common body, `{"code", "message"}`
 * (ADR 0004). Components show it with `errorMessage` and may switch on `code`;
 * `message` is the API's English text, not one for the user.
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
 * Why the API refused the request, in the user's language, or `fallback` when
 * the API did not say.
 */
export function errorMessage(error: unknown, fallback: string): string {
  if (!(error instanceof ApiError)) return fallback;
  if (error.code === 'INVALID_REQUEST') {
    return invalidRequestMessage(error.message);
  }
  const text = API_ERROR_MESSAGES[error.code] ?? error.message;
  // Which of the recipients it is only comes in the API's text.
  const email = error.code === 'UNKNOWN_RECIPIENT' && error.message.match(/[^\s:]+@[^\s:]+/)?.[0];
  return email ? `${text}: ${email}` : text;
}

function invalidRequestMessage(message: string): string {
  const known = INVALID_REQUEST_MESSAGES[message];
  if (known) return known;
  for (const { pattern, text } of INVALID_REQUEST_PATTERNS) {
    const match = message.match(pattern);
    if (match) return text(match);
  }
  return INVALID_REQUEST_FALLBACK;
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
