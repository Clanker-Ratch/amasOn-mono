import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiHelpTicketsService } from './api-help-tickets.service';

describe('ApiHelpTicketsService', () => {
  it('sends the message and every file as one multipart form', async () => {
    TestBed.configureTestingModule({
      providers: [ApiHelpTicketsService, provideHttpClient(), provideHttpClientTesting()],
    });
    const service = TestBed.inject(ApiHelpTicketsService);
    const http = TestBed.inject(HttpTestingController);
    const photo = new File(['one'], 'photo.jpg', { type: 'image/jpeg' });
    const note = new File(['two'], 'note.txt', { type: 'text/plain' });

    const opened = service.open('Broken box', [photo, note]);
    const request = http.expectOne('/api/v1/help/tickets');
    expect(request.request.method).toBe('POST');
    const form = request.request.body as FormData;
    expect(form.get('message')).toBe('Broken box');
    expect(form.getAll('files').map((file) => (file as File).name)).toEqual([
      'photo.jpg',
      'note.txt',
    ]);
    request.flush(
      { number: 7, created_at: '2026-12-20T13:30:00+01:00', attachments: 2 },
      { status: 201, statusText: 'Created' },
    );
    expect((await opened).number).toBe(7);
    http.verify();
  });
});
