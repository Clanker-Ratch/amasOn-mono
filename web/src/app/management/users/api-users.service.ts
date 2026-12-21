import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  Department,
  MailClientAccess,
  NewUser,
  Role,
  User,
  UserFilters,
  UserPatch,
  UsersService,
  UserWithRoles,
} from './users.service';

/** Users and roles through `/api/v1/users` (USR-07). */
@Injectable()
export class ApiUsersService extends UsersService {
  private readonly http = inject(HttpClient);

  list(filters: UserFilters): Promise<User[]> {
    // Only the filters that are set, so the API does not get empty ones.
    const params: Record<string, string | number | boolean> = {};
    if (filters.group) params['group'] = filters.group;
    if (filters.type) params['type'] = filters.type;
    if (filters.department_id !== undefined) params['department_id'] = filters.department_id;
    if (filters.active !== undefined) params['active'] = filters.active;
    return apiCall(this.http.get<User[]>('/api/v1/users', { params }));
  }

  get(id: number): Promise<UserWithRoles> {
    return apiCall(this.http.get<UserWithRoles>(`/api/v1/users/${id}`));
  }

  create(user: NewUser): Promise<User> {
    return apiCall(this.http.post<User>('/api/v1/users', user));
  }

  update(id: number, patch: UserPatch): Promise<User> {
    return apiCall(this.http.patch<User>(`/api/v1/users/${id}`, patch));
  }

  roles(): Promise<Role[]> {
    return apiCall(this.http.get<Role[]>('/api/v1/roles'));
  }

  departments(): Promise<Department[]> {
    return apiCall(this.http.get<Department[]>('/api/v1/departments'));
  }

  async assignRole(userId: number, roleId: number): Promise<void> {
    await apiCall(this.http.put(`/api/v1/users/${userId}/roles/${roleId}`, null));
  }

  async revokeRole(userId: number, roleId: number): Promise<void> {
    await apiCall(this.http.delete(`/api/v1/users/${userId}/roles/${roleId}`));
  }

  mailClientPassword(userId: number): Promise<MailClientAccess> {
    return apiCall(this.http.put<MailClientAccess>(`/api/v1/users/${userId}/mail-password`, null));
  }
}
