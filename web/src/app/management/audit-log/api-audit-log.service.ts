import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { AuditEntry, AuditFilters, AuditLogService } from './audit-log.service';

/** The activity log through `GET /api/v1/audit-log` (AUD-01). */
@Injectable()
export class ApiAuditLogService extends AuditLogService {
  private readonly http = inject(HttpClient);

  entries(filters: AuditFilters): Promise<AuditEntry[]> {
    const params: Record<string, string | number> = {
      limit: filters.limit,
      offset: filters.offset,
    };
    if (filters.user !== undefined) params['user'] = filters.user;
    if (filters.entity) params['entity'] = filters.entity;
    if (filters.from) params['from'] = filters.from;
    if (filters.before) params['before'] = filters.before;
    return apiCall(this.http.get<AuditEntry[]>('/api/v1/audit-log', { params }));
  }
}
