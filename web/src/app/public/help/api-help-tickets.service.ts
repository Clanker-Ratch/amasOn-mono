import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import { HelpTicketsService, OpenedTicket } from './help-tickets.service';

/** Tickets through `/api/v1/help/tickets` (#509). */
@Injectable()
export class ApiHelpTicketsService extends HelpTicketsService {
  private readonly http = inject(HttpClient);

  open(message: string, files: readonly File[]): Promise<OpenedTicket> {
    const form = new FormData();
    form.append('message', message);
    for (const file of files) form.append('files', file, file.name);
    return apiCall(this.http.post<OpenedTicket>('/api/v1/help/tickets', form));
  }
}
