import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { Roles } from './roles';

const role = { id: 8, name: 'Dispatch viewer', department_id: 10 };
const details = { ...role, description: null, permission_ids: [1] };

async function render() {
  await TestBed.configureTestingModule({
    imports: [Roles],
    providers: [provideHttpClient(), provideHttpClientTesting()],
  }).compileComponents();
  const fixture = TestBed.createComponent(Roles);
  const http = TestBed.inject(HttpTestingController);
  http.expectOne('/api/v1/roles').flush([role]);
  http.expectOne('/api/v1/departments').flush([
    { id: 10, name: 'Logistics' },
    { id: 20, name: 'Administration' },
  ]);
  http.expectOne('/api/v1/permissions').flush([
    { id: 1, code: 'tracking.view', description: 'Read tracking', department_id: null },
    { id: 2, code: 'billing.issue', description: 'Issue invoices', department_id: 20 },
    { id: 3, code: 'shipments.manage', description: 'Manage shipments', department_id: 10 },
  ]);
  await fixture.whenStable();
  const element = fixture.nativeElement as HTMLElement;
  const button = (label: string) =>
    Array.from(element.querySelectorAll<HTMLButtonElement>('button')).find(
      (button) =>
        button.textContent?.trim() === label || button.getAttribute('aria-label') === label,
    )!;
  return { fixture, http, element, button };
}

function input(element: HTMLInputElement, value: string) {
  element.value = value;
  element.dispatchEvent(new Event('input'));
}

describe('Roles', () => {
  afterEach(() => TestBed.inject(HttpTestingController).verify());

  it('creates a role and lets the administrator select its compatible permissions', async () => {
    const { fixture, http, element, button } = await render();
    button('New role').click();
    await fixture.whenStable();
    input(element.querySelector<HTMLInputElement>('input[name="name"]')!, 'Custom');
    const department = element.querySelector<HTMLSelectElement>('select[name="department"]')!;
    department.value = '10';
    department.dispatchEvent(new Event('change'));
    await fixture.whenStable();
    button('Create role').click();
    const create = http.expectOne('/api/v1/roles');
    expect(create.request.method).toBe('POST');
    expect(create.request.body).toEqual({ name: 'Custom', description: null, department_id: 10 });
    create.flush({
      id: 9,
      name: 'Custom',
      department_id: 10,
      description: null,
      permission_ids: [],
    });
    await fixture.whenStable();
    expect(element.textContent).toContain('tracking.view');
    expect(element.textContent).not.toContain('billing.issue');
    const boxes = element.querySelectorAll<HTMLInputElement>('input[type="checkbox"]');
    expect(boxes.length).toBe(2);
    boxes[0].click();
    await fixture.whenStable();
    button('Save permissions').click();
    const permissions = http.expectOne('/api/v1/roles/9/permissions');
    expect(permissions.request.method).toBe('PUT');
    expect(permissions.request.body).toEqual({ permission_ids: [1] });
    permissions.flush({
      id: 9,
      name: 'Custom',
      department_id: 10,
      description: null,
      permission_ids: [1],
    });
    await fixture.whenStable();
    expect(element.querySelector('[role="status"]')?.textContent).toContain('Permissions saved');
  });

  it('edits existing roles and explains a role-in-use conflict without losing the list', async () => {
    const { fixture, http, element, button } = await render();
    button('Edit Dispatch viewer').click();
    http.expectOne('/api/v1/roles/8').flush(details);
    await fixture.whenStable();
    input(element.querySelector<HTMLInputElement>('input[name="name"]')!, 'Custom viewer');
    await fixture.whenStable();
    button('Save role').click();
    const patch = http.expectOne('/api/v1/roles/8');
    expect(patch.request.method).toBe('PATCH');
    expect(patch.request.body.name).toBe('Custom viewer');
    patch.flush({ ...details, name: 'Custom viewer' });
    await fixture.whenStable();
    button('Close').click();
    await fixture.whenStable();
    button('Delete Custom viewer').click();
    await fixture.whenStable();
    button('Delete role').click();
    const deletion = http.expectOne('/api/v1/roles/8');
    expect(deletion.request.method).toBe('DELETE');
    deletion.flush(
      { code: 'ROLE_IN_USE', message: 'Remove the role from its users first.' },
      { status: 409, statusText: 'Conflict' },
    );
    await fixture.whenStable();
    expect(element.querySelector('[role="alert"]')?.textContent).toContain(
      'Remove the role from its users or document grants',
    );
    expect(element.querySelector('.role-row')?.textContent).toContain('Custom viewer');
    button('Delete role').click();
    http.expectOne('/api/v1/roles/8').flush(null);
    await fixture.whenStable();
    expect(element.querySelector('.role-row')).toBeNull();
  });
});
