import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { Department, Role } from '../users/users.service';

export interface RoleDetails extends Role {
  readonly description: string | null;
  readonly permission_ids: readonly number[];
}

export interface RoleFields {
  readonly name: string;
  readonly department_id: number | null;
  readonly description: string | null;
}

export interface Permission {
  readonly id: number;
  readonly code: string;
  readonly description: string | null;
  readonly department_id: number | null;
}

@Injectable({ providedIn: 'root' })
export class RolesService {
  private readonly http = inject(HttpClient);

  list(): Promise<Role[]> {
    return apiCall(this.http.get<Role[]>('/api/v1/roles'));
  }

  departments(): Promise<Department[]> {
    return apiCall(this.http.get<Department[]>('/api/v1/departments'));
  }

  permissions(): Promise<Permission[]> {
    return apiCall(this.http.get<Permission[]>('/api/v1/permissions'));
  }

  get(id: number): Promise<RoleDetails> {
    return apiCall(this.http.get<RoleDetails>(`/api/v1/roles/${id}`));
  }

  create(role: RoleFields): Promise<RoleDetails> {
    return apiCall(this.http.post<RoleDetails>('/api/v1/roles', role));
  }

  update(id: number, role: RoleFields): Promise<RoleDetails> {
    return apiCall(this.http.patch<RoleDetails>(`/api/v1/roles/${id}`, role));
  }

  replacePermissions(id: number, permissionIds: readonly number[]): Promise<RoleDetails> {
    return apiCall(
      this.http.put<RoleDetails>(`/api/v1/roles/${id}/permissions`, {
        permission_ids: permissionIds,
      }),
    );
  }

  async delete(id: number): Promise<void> {
    await apiCall(this.http.delete(`/api/v1/roles/${id}`));
  }
}
