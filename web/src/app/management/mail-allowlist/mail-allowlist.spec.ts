import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { MailAllowlist } from './mail-allowlist';

async function render(entries: unknown[]) {
  await TestBed.configureTestingModule({
    imports: [MailAllowlist],
    providers: [provideHttpClient(), provideHttpClientTesting()],
  }).compileComponents();
  const fixture = TestBed.createComponent(MailAllowlist);
  const http = TestBed.inject(HttpTestingController);
  http.expectOne('/api/v1/mail/allowlist').flush(entries);
  await fixture.whenStable();
  const element = fixture.nativeElement as HTMLElement;
  return { fixture, http, element };
}

describe('MailAllowlist', () => {
  afterEach(() => TestBed.inject(HttpTestingController).verify());

  it('adds an entry in order and clears the field', async () => {
    const { fixture, http, element } = await render([{ entry: 'zeta.com', kind: 'domain' }]);
    const field = element.querySelector<HTMLInputElement>('input[name="entry"]')!;
    field.value = ' Partner.com ';
    field.dispatchEvent(new Event('input'));
    await fixture.whenStable();
    element.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    const request = http.expectOne('/api/v1/mail/allowlist');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({ entry: 'Partner.com' });
    request.flush({ entry: 'partner.com', kind: 'domain' }, { status: 201, statusText: 'Created' });
    await fixture.whenStable();
    const rows = Array.from(element.querySelectorAll('li strong')).map((row) => row.textContent);
    expect(rows).toEqual(['partner.com', 'zeta.com']);
    expect(field.value).toBe('');
    expect(element.querySelector('[role="status"]')?.textContent).toContain('partner.com');
  });

  it('shows why the server refused an entry', async () => {
    const { fixture, http, element } = await render([]);
    expect(element.textContent).toContain('The list is empty');
    const field = element.querySelector<HTMLInputElement>('input[name="entry"]')!;
    field.value = 'amason.com';
    field.dispatchEvent(new Event('input'));
    await fixture.whenStable();
    element.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    http
      .expectOne('/api/v1/mail/allowlist')
      .flush(
        { code: 'OWN_DOMAIN', message: 'mail inside the company is always allowed' },
        { status: 422, statusText: 'Unprocessable Entity' },
      );
    await fixture.whenStable();
    expect(element.querySelector('[role="alert"]')?.textContent).toContain(
      'mail inside the company is always allowed',
    );
  });

  it('removes an entry, escaping it in the path', async () => {
    const { fixture, http, element } = await render([
      { entry: 'ana@partner.com', kind: 'address' },
    ]);
    expect(element.textContent).toContain('Address');
    element
      .querySelector<HTMLButtonElement>('button[aria-label="Remove ana@partner.com"]')!
      .click();
    const request = http.expectOne('/api/v1/mail/allowlist/ana%40partner.com');
    expect(request.request.method).toBe('DELETE');
    request.flush(null, { status: 204, statusText: 'No Content' });
    await fixture.whenStable();
    expect(element.querySelectorAll('li').length).toBe(0);
  });
});
