import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { DocumentsService } from './documents.service';
import { FakeDocumentsService } from './fake-documents.service';

describe('Documents page', () => {
  let harness: RouterTestingHarness;

  beforeEach(async () => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DocumentsService, useClass: FakeDocumentsService },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string, url: string): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl(url);
    return settle();
  }

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  const names = (page: HTMLElement, selector: string) =>
    Array.from(page.querySelectorAll(selector)).map((element) => element.textContent!.trim());

  it('shows the folder tree the user can view', async () => {
    const page = await openAs('sales@amason.com', '/app/documents');

    expect(names(page, 'button.folder')).toEqual([
      'Company',
      'Customers',
      'Bodegas Jerez',
      'Ferretería López',
    ]);
    expect(page.textContent).toContain('Pick a folder');
  });

  it('lists the documents of the folder opened', async () => {
    const page = await openAs('sales@amason.com', '/app/documents');

    Array.from(page.querySelectorAll<HTMLButtonElement>('button.folder'))
      .find((button) => button.textContent!.includes('Ferretería'))!
      .click();
    await settle();

    expect(names(page, '.document-list tbody td:first-child')).toEqual(['Framework agreement.txt']);
    expect(page.querySelector('button.folder.open')!.textContent).toContain('Ferretería');
  });

  it('hides the upload in a view-only folder', async () => {
    const page = await openAs('sales@amason.com', '/app/documents?folder=1');

    expect(page.querySelector('.drop-zone')).toBeNull();
    expect(page.textContent).toContain('View only');
    expect(names(page, '.document-list tbody td:first-child')).toEqual([
      'Holiday calendar 2027.txt',
    ]);
  });

  it('uploads the files dropped on the folder', async () => {
    const page = await openAs('sales@amason.com', '/app/documents?folder=4');
    expect(page.textContent).toContain('This folder is empty');

    const drop = new Event('drop', { cancelable: true });
    Object.defineProperty(drop, 'dataTransfer', {
      value: { files: [new File(['a'], 'Order 12.txt'), new File(['b'], 'Order 13.txt')] },
    });
    page.querySelector('.drop-zone')!.dispatchEvent(drop);

    await vi.waitFor(() =>
      expect(names(page, '.document-list tbody td:first-child')).toEqual([
        'Order 12.txt',
        'Order 13.txt',
      ]),
    );
    expect(drop.defaultPrevented).toBe(true);
    expect(page.querySelector('[role=status]')!.textContent).toContain('2 files uploaded');
  });

  it('downloads a document through the service', async () => {
    const createObjectURL = vi.fn(() => 'blob:test');
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() }));
    const page = await openAs('sales@amason.com', '/app/documents?folder=3');

    page.querySelector<HTMLButtonElement>('.document-list button')!.click();

    await vi.waitFor(() => expect(createObjectURL).toHaveBeenCalledOnce());
    vi.unstubAllGlobals();
  });
});
