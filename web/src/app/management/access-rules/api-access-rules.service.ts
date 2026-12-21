import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { AccessRules, AccessRulesService } from './access-rules.service';

const URL = '/api/v1/access-rules';

/** The rules through `GET /api/v1/access-rules?role=` or `?user=` (#558). */
@Injectable()
export class ApiAccessRulesService extends AccessRulesService {
  private readonly http = inject(HttpClient);

  ofRole(id: number): Promise<AccessRules> {
    return apiCall(this.http.get<AccessRules>(URL, { params: { role: id } }));
  }

  ofUser(id: number): Promise<AccessRules> {
    return apiCall(this.http.get<AccessRules>(URL, { params: { user: id } }));
  }
}
