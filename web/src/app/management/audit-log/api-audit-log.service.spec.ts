import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiAuditLogService } from './api-audit-log.service';
import { startOfDay } from './audit-log.service';

describe('ApiAuditLogService', () => {
  let audit: ApiAuditLogService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiAuditLogService, provideHttpClient(), provideHttpClientTesting()],
    });
    audit = TestBed.inject(ApiAuditLogService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('asks for one page without empty filters', async () => {
    const entries = audit.entries({ limit: 50, offset: 0 });

    const request = http.expectOne((req) => req.url === '/api/v1/audit-log');
    expect(request.request.params.keys().sort()).toEqual(['limit', 'offset']);
    request.flush([]);

    expect(await entries).toEqual([]);
  });

  it('sends every filter it is given', async () => {
    const entries = audit.entries({
      user: 7,
      entity: 'document',
      action: 'abandoned',
      result: 'error',
      from: '2026-12-14T23:00:00.000Z',
      before: '2026-12-15T23:00:00.000Z',
      limit: 50,
      offset: 50,
    });

    const request = http.expectOne((req) => req.url === '/api/v1/audit-log');
    const params = request.request.params;
    expect(params.get('user')).toBe('7');
    expect(params.get('entity')).toBe('document');
    expect(params.get('action')).toBe('abandoned');
    expect(params.get('result')).toBe('error');
    expect(params.get('from')).toBe('2026-12-14T23:00:00.000Z');
    expect(params.get('before')).toBe('2026-12-15T23:00:00.000Z');
    expect(params.get('offset')).toBe('50');
    request.flush([]);
    await entries;
  });
});

describe('ApiAuditLogService export', () => {
  let audit: ApiAuditLogService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [ApiAuditLogService, provideHttpClient(), provideHttpClientTesting()],
    });
    audit = TestBed.inject(ApiAuditLogService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('downloads the file with the filters and the format', async () => {
    const file = audit.export('pdf', { entity: 'document', action: 'failed' });

    const request = http.expectOne((req) => req.url === '/api/v1/audit-log/export');
    expect(request.request.responseType).toBe('blob');
    expect(request.request.params.keys().sort()).toEqual(['action', 'entity', 'format']);
    expect(request.request.params.get('format')).toBe('pdf');
    request.flush(new Blob(['id']));

    expect((await file).size).toBe(2);
  });

  it('reads the API error out of the blob body', async () => {
    const file = audit.export('pdf', {});

    http
      .expectOne((req) => req.url === '/api/v1/audit-log/export')
      .flush(
        new Blob([JSON.stringify({ code: 'EXPORT_TOO_LARGE', message: 'Narrow the filters.' })]),
        { status: 422, statusText: 'Unprocessable Entity' },
      );

    await expect(file).rejects.toMatchObject({ code: 'EXPORT_TOO_LARGE', status: 422 });
  });
});

describe('startOfDay', () => {
  it('is local midnight of the picked date, moved by whole days', () => {
    expect(new Date(startOfDay('2026-12-15')).getDate()).toBe(15);
    expect(new Date(startOfDay('2026-12-15')).getHours()).toBe(0);
    expect(new Date(startOfDay('2026-12-31', 1)).getMonth()).toBe(0);
  });
});
