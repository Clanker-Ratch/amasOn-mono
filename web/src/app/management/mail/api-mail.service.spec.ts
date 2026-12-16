import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { ApiMailService } from './api-mail.service';
import { MessageNotFoundError, RecipientNotCollaboratorError } from './mail.service';

describe('ApiMailService', () => {
  let mail: ApiMailService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiMailService, provideHttpClient(), provideHttpClientTesting()],
    });
    mail = TestBed.inject(ApiMailService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  const summary = (id: number, sent_at: string) => ({
    id,
    from: 'sales@amason.com',
    to: ['logistics@amason.com'],
    subject: `Message ${id}`,
    sent_at,
    read: false,
  });

  it('lists the inbox newest first', async () => {
    const inbox = mail.inbox();

    http
      .expectOne('/api/v1/messages?folder=inbox')
      .flush([summary(1, '2026-12-14T09:00:00+01:00'), summary(2, '2026-12-15T09:00:00+01:00')]);

    expect((await inbox).map((message) => message.id)).toEqual([2, 1]);
  });

  it('opens a message, and treats a 404 as a message that does not exist', async () => {
    const found = mail.message(1);
    http
      .expectOne('/api/v1/messages/1')
      .flush({ ...summary(1, '2026-12-15T09:00:00+01:00'), body: 'Hi' });
    expect((await found).body).toBe('Hi');

    const missing = mail.message(9);
    http
      .expectOne('/api/v1/messages/9')
      .flush({ code: 'NOT_FOUND', message: 'Message not found' }, { status: 404, statusText: '' });
    await expect(missing).rejects.toBeInstanceOf(MessageNotFoundError);
  });

  it('marks a message as read', async () => {
    const done = mail.markAsRead(3);

    const request = http.expectOne('/api/v1/messages/3');
    expect(request.request.method).toBe('PATCH');
    expect(request.request.body).toEqual({ read: true });
    request.flush({});
    await done;
  });

  it('sends a message and reports the reason the API gives', async () => {
    const message = { to: ['ghost@amason.com'], subject: 'Hello', body: 'Hi' };
    const sent = mail.send(message);

    const request = http.expectOne({ method: 'POST', url: '/api/v1/messages' });
    expect(request.request.body).toEqual(message);
    request.flush(
      { code: 'UNKNOWN_RECIPIENT', message: 'Unknown recipient: ghost@amason.com' },
      { status: 422, statusText: '' },
    );

    await expect(sent).rejects.toEqual(
      new ApiError(422, 'UNKNOWN_RECIPIENT', 'Unknown recipient: ghost@amason.com'),
    );
  });

  it('refuses external mail to contacts that are not approved', async () => {
    const message = { to: ['buyer@example.com'], subject: 'Offer', body: 'Hi' };
    const sent = mail.sendExternal(message);

    http
      .expectOne('/api/v1/messages')
      .flush(
        { code: 'RECIPIENT_NOT_APPROVED', message: 'Not approved' },
        { status: 409, statusText: '' },
      );

    await expect(sent).rejects.toEqual(new RecipientNotCollaboratorError(['buyer@example.com']));
  });

  it('has no directory of colleagues: addresses are typed', async () => {
    expect(await mail.colleagues()).toEqual([]);
  });
});
