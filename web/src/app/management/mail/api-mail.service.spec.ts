import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { ApiMailService } from './api-mail.service';
import {
  AttachmentNotFoundError,
  MessageNotFoundError,
  RecipientNotCollaboratorError,
} from './mail.service';

describe('ApiMailService', () => {
  let mail: ApiMailService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [
        ApiMailService,
        provideHttpClient(),
        provideHttpClientTesting(),
        { provide: AuthService, useValue: { user: () => ({ email: 'Ana.Ruiz@amason.com' }) } },
      ],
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

  it('deletes a message and treats 404 as one that does not exist', async () => {
    const deleted = mail.delete(7);
    const request = http.expectOne('/api/v1/messages/7');
    expect(request.request.method).toBe('DELETE');
    request.flush(null, { status: 204, statusText: 'No Content' });
    await deleted;

    const missing = mail.delete(8);
    http
      .expectOne('/api/v1/messages/8')
      .flush(
        { code: 'NOT_FOUND', message: 'message not found' },
        { status: 404, statusText: 'Not Found' },
      );
    await expect(missing).rejects.toBeInstanceOf(MessageNotFoundError);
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

  it('sends attachments as multipart, with the message as JSON in its own field', async () => {
    const file = new File(['%PDF'], 'label.pdf', { type: 'application/pdf' });
    const sent = mail.send({
      to: ['sales@amason.com'],
      subject: 'Label',
      body: 'Hi',
      attachments: [file],
    });

    const request = http.expectOne({ method: 'POST', url: '/api/v1/messages' });
    const form = request.request.body as FormData;
    expect(JSON.parse(form.get('message') as string)).toEqual({
      to: ['sales@amason.com'],
      subject: 'Label',
      body: 'Hi',
    });
    expect((form.getAll('file') as File[]).map((part) => part.name)).toEqual(['label.pdf']);
    request.flush({});
    await sent;
  });

  it('downloads an attachment, and treats a 404 as one that does not exist', async () => {
    const found = mail.downloadAttachment(4, 7);
    const request = http.expectOne('/api/v1/messages/4/attachments/7');
    expect(request.request.responseType).toBe('blob');
    request.flush(new Blob(['%PDF']));
    expect(await (await found).text()).toBe('%PDF');

    const missing = mail.downloadAttachment(4, 8);
    http
      .expectOne('/api/v1/messages/4/attachments/8')
      .flush(new Blob(['{}']), { status: 404, statusText: '' });
    await expect(missing).rejects.toBeInstanceOf(AttachmentNotFoundError);
  });

  it('finds colleagues by name through the people search, without the user', async () => {
    const found = mail.findColleagues(' ruiz  an ');
    const request = http.expectOne(
      (req) => req.url === '/api/v1/documents/people' && req.params.get('q') === 'ruiz',
    );
    request.flush([
      { id: 1, name: 'Ana Ruiz', email: 'ana.ruiz@amason.com', department: 'administration' },
      { id: 2, name: 'Andrés Ruiz', email: 'andres@amason.com', department: null },
      { id: 3, name: 'Luis Gómez', email: 'ruiz.backup@amason.com', department: 'logistics' },
      { id: 4, name: 'Juan Truizo', email: 'juan@amason.com', department: 'logistics' },
    ]);

    // Ana is the user; Luis matched only by address; Juan only inside a word.
    expect(await found).toEqual([{ name: 'Andrés Ruiz', email: 'andres@amason.com' }]);
  });

  it('does not search for blank text', async () => {
    expect(await mail.findColleagues('   ')).toEqual([]);
    http.expectNone('/api/v1/documents/people');
  });
});
