import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';

/** An outside domain or address mail may be exchanged with (#552). */
export interface AllowedEntry {
  readonly entry: string;
  readonly kind: 'domain' | 'address';
}

@Injectable({ providedIn: 'root' })
export class MailAllowlistService {
  private readonly http = inject(HttpClient);

  list(): Promise<AllowedEntry[]> {
    return apiCall(this.http.get<AllowedEntry[]>('/api/v1/mail/allowlist'));
  }

  add(entry: string): Promise<AllowedEntry> {
    return apiCall(this.http.post<AllowedEntry>('/api/v1/mail/allowlist', { entry }));
  }

  async remove(entry: string): Promise<void> {
    await apiCall(this.http.delete<void>(`/api/v1/mail/allowlist/${encodeURIComponent(entry)}`));
  }
}
