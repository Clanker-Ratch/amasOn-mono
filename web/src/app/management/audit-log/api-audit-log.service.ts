import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { apiCall, toApiError } from '../../api/api-error';
import {
  AuditCriteria,
  AuditEntry,
  AuditExportFormat,
  AuditFilters,
  AuditLogService,
} from './audit-log.service';

/** The activity log through `GET /api/v1/audit-log` (AUD-01). */
@Injectable()
export class ApiAuditLogService extends AuditLogService {
  private readonly http = inject(HttpClient);

  entries(filters: AuditFilters): Promise<AuditEntry[]> {
    const params: Record<string, string | number> = {
      ...criteria(filters),
      limit: filters.limit,
      offset: filters.offset,
    };
    return apiCall(this.http.get<AuditEntry[]>('/api/v1/audit-log', { params }));
  }

  async export(format: AuditExportFormat, filters: AuditCriteria): Promise<Blob> {
    const params = { ...criteria(filters), format };
    try {
      return await firstValueFrom(
        this.http.get('/api/v1/audit-log/export', { params, responseType: 'blob' }),
      );
    } catch (error) {
      throw toApiError(await withJsonBody(error));
    }
  }
}

/** Only the filters that are set, so the API does not get empty ones. */
function criteria(filters: AuditCriteria): Record<string, string | number> {
  const params: Record<string, string | number> = {};
  if (filters.user !== undefined) params['user'] = filters.user;
  if (filters.entity) params['entity'] = filters.entity;
  if (filters.action) params['action'] = filters.action;
  if (filters.result) params['result'] = filters.result;
  if (filters.from) params['from'] = filters.from;
  if (filters.before) params['before'] = filters.before;
  return params;
}

/**
 * A request for a file gets its error body as a Blob too. It is read as JSON
 * so the user sees the API's message, such as "narrow the filters".
 */
async function withJsonBody(error: unknown): Promise<unknown> {
  if (!(error instanceof HttpErrorResponse) || !(error.error instanceof Blob)) return error;
  try {
    return new HttpErrorResponse({
      error: JSON.parse(await error.error.text()),
      status: error.status,
      statusText: error.statusText,
      url: error.url ?? undefined,
    });
  } catch {
    return error;
  }
}
