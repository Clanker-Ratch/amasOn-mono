import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { By } from '@angular/platform-browser';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { SessionUser } from '../../auth/session-user';
import { CollaboratorApplication } from '../../management/collaborators/collaborator-applications.service';
import { BecomeCollaborator } from './become-collaborator';
import { LocationPicker } from './location-picker';
import { MyApplication, MyApplicationsService } from './my-applications.service';

const CUSTOMER: SessionUser = {
  email: 'ana@example.com',
  department: null,
  is_department_head: false,
  type: 'customer',
  permissions: [],
};

const DRIVER: CollaboratorApplication = {
  id: 3,
  collaborator_id: 9,
  collaborator_name: 'Ana López',
  service: 'driver',
  status: 'rejected',
  requested_at: '2026-12-17 10:00:00',
  reviewed_by: 1,
  reviewed_at: '2026-12-17 11:00:00',
  reason: 'No driving licence',
  pickup_point: null,
};

describe('BecomeCollaborator', () => {
  async function setUp(
    mine: MyApplication[] = [],
    user: SessionUser | null = CUSTOMER,
    hasCollaborator = mine.length > 0,
  ) {
    const applications = {
      mine: vi.fn().mockResolvedValue({ applications: mine, hasCollaborator }),
      apply: vi.fn().mockResolvedValue({ ...DRIVER, status: 'pending', reason: null }),
      details: vi.fn().mockResolvedValue({
        type: 'individual',
        tax_id: '12345678Z',
        legal_name: 'Ana López',
        trade_name: null,
        email: 'ana@example.com',
        phone: null,
        address: null,
        postal_code: null,
        city: 'Málaga',
      }),
    };
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: signal(user) } },
        { provide: MyApplicationsService, useValue: applications },
      ],
    });
    const fixture = TestBed.createComponent(BecomeCollaborator);
    const page = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
    const type = async (name: string, value: string, scope = '') => {
      const field = page.querySelector<HTMLInputElement>(
        `${scope} [formcontrolname="${name}"]`.trim(),
      )!;
      field.value = value;
      field.dispatchEvent(new Event('input'));
      await fixture.whenStable();
    };
    const button = (text: string) =>
      Array.from(page.querySelectorAll('button')).find((b) => b.textContent!.includes(text))!;
    const press = async (text: string) => {
      button(text).click();
      await fixture.whenStable();
    };
    const confirm = async () => {
      const box = page.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
      box.checked = true;
      box.dispatchEvent(new Event('change'));
      await fixture.whenStable();
    };
    /** Fills in where the pickup point is and clicks the map. */
    const locate = async (mark = true) => {
      await type('address', ' Calle de Goya 5 ', '.location');
      await type('postal_code', '28001', '.location');
      await type('city', 'Madrid', '.location');
      await type('opening_hours', 'Mon-Fri 9:00-14:00', '.location');
      if (mark) {
        const picker = fixture.debugElement.query(By.directive(LocationPicker));
        (picker.componentInstance as LocationPicker).picked.emit({
          latitude: 40.4247,
          longitude: -3.6835,
        });
      }
      await fixture.whenStable();
    };
    const attachImage = async (
      file = new File(['synthetic'], 'test.png', { type: 'image/png' }),
    ) => {
      const input = page.querySelector<HTMLInputElement>('input[type="file"]')!;
      Object.defineProperty(input, 'files', { configurable: true, value: [file] });
      input.dispatchEvent(new Event('change'));
      await fixture.whenStable();
      return file;
    };
    return { fixture, page, applications, type, button, press, confirm, locate, attachImage };
  }

  it('asks for a customer account to anyone else', async () => {
    const { page, applications } = await setUp([], { ...CUSTOMER, type: 'employee' });

    expect(page.textContent).toContain('needs a customer account');
    expect(applications.mine).not.toHaveBeenCalled();
  });

  it('lists my applications with their status and reason', async () => {
    const { page } = await setUp([DRIVER]);

    const row = page.querySelector('tbody tr')!.textContent!;
    expect(row).toContain('Driver');
    expect(row).toContain('Rejected');
    expect(row).toContain('No driving licence');
  });

  it('sends the details with the first application', async () => {
    const { page, applications, type, press, attachImage } = await setUp([]);

    await press('Driver');
    await type('tax_id', '12345678Z');
    await type('legal_name', ' Ana López ');
    await type('city', 'Málaga');
    await press('Apply to be a driver');
    expect(applications.apply).not.toHaveBeenCalled();
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('Attach an image');
    await attachImage(new File(['text'], 'test.txt', { type: 'text/plain' }));
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('JPEG, PNG or WebP');
    const image = await attachImage();
    await press('Apply to be a driver');

    expect(applications.apply).toHaveBeenCalledWith(
      {
        service: 'driver',
        collaborator: {
          type: 'individual',
          tax_id: '12345678Z',
          legal_name: 'Ana López',
          trade_name: null,
          email: null,
          phone: null,
          address: null,
          postal_code: null,
          city: 'Málaga',
        },
      },
      image,
    );
    expect(page.textContent).toContain('Logistics will review it');
    expect(applications.mine).toHaveBeenCalledTimes(2);
  });

  it('does not send without the required details', async () => {
    const { page, applications, press } = await setUp([]);

    await press('Pickup point');
    await press('Apply to be a pickup point');

    expect(applications.apply).not.toHaveBeenCalled();
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('marked in red');
  });

  it('shows the saved details and sends them only once they are confirmed', async () => {
    const { page, applications, press, confirm, locate } = await setUp([DRIVER]);

    await press('Pickup point');
    expect(page.querySelector('[formcontrolname="tax_id"]')).toBeNull();
    expect(page.textContent).toContain('12345678Z');
    expect(page.textContent).toContain('Ana López');

    await locate();
    await press('Apply to be a pickup point');
    expect(applications.apply).not.toHaveBeenCalled();
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('Confirm that');

    await confirm();
    await press('Apply to be a pickup point');
    expect(applications.apply).toHaveBeenCalledWith({
      service: 'pickup_point',
      pickup_point: {
        address: 'Calle de Goya 5',
        postal_code: '28001',
        city: 'Madrid',
        latitude: 40.4247,
        longitude: -3.6835,
        opening_hours: 'Mon-Fri 9:00-14:00',
      },
    });
  });

  it('does not send a pickup point without where it is', async () => {
    const { page, applications, press, confirm, locate } = await setUp([DRIVER]);

    await press('Pickup point');
    await confirm();
    await press('Apply to be a pickup point');
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('marked in red');

    await locate(false);
    await press('Apply to be a pickup point');
    expect(applications.apply).not.toHaveBeenCalled();
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('Mark your shop');
  });

  it('asks a driver for no location', async () => {
    const { page, press } = await setUp([DRIVER]);

    await press('Driver');
    expect(page.querySelector('app-location-picker')).toBeNull();
  });

  it('explains when seller applications are unavailable', async () => {
    const { page, applications, type, press, attachImage } = await setUp([]);
    applications.apply.mockRejectedValue(
      new ApiError(503, 'SELLER_APPLICATIONS_UNAVAILABLE', 'raw'),
    );

    await press('Seller');
    await type('tax_id', '12345678Z');
    await type('legal_name', 'Ana López');
    await attachImage();
    await press('Apply to be a seller');

    expect(page.querySelector('[role="alert"]')!.textContent).toContain('temporarily unavailable');
  });

  it('does not offer a service with a pending or approved application', async () => {
    const { button } = await setUp([{ ...DRIVER, status: 'pending', reason: null }]);

    expect(button('Driver').disabled).toBe(true);
    expect(button('Pickup point').disabled).toBe(false);
  });

  it('sends a seller application and identifies who reviews it', async () => {
    const { page, applications, type, press, attachImage } = await setUp([]);
    applications.mine.mockResolvedValueOnce({
      applications: [{ ...DRIVER, service: 'seller', status: 'pending', reason: null }],
      hasCollaborator: true,
    });

    await press('Seller');
    await type('tax_id', '12345678Z');
    await type('legal_name', 'Ana López');
    const image = await attachImage();
    await press('Apply to be a seller');

    expect(applications.apply).toHaveBeenCalledWith(
      expect.objectContaining({
        service: 'seller',
        collaborator: expect.objectContaining({ legal_name: 'Ana López' }),
      }),
      image,
    );
    expect(page.textContent).toContain('Administration will review it');
    expect(page.querySelector('tbody tr')?.textContent).toContain('Pending review');
    expect(page.querySelector('tbody tr')?.textContent).toContain('Seller');
  });

  it('lets an imported collaborator request seller access without repeating details', async () => {
    const { page, applications, press, confirm } = await setUp([], CUSTOMER, true);
    await press('Seller');
    expect(page.querySelector('[formcontrolname="tax_id"]')).toBeNull();
    await confirm();
    await press('Apply to be a seller');
    expect(applications.apply).toHaveBeenCalledWith({ service: 'seller' });
  });

  it('keeps seller and logistics applications that share an ID', async () => {
    const { page, button } = await setUp([
      DRIVER,
      { ...DRIVER, service: 'seller', status: 'approved', reason: null },
    ]);
    expect(page.querySelectorAll('tbody tr')).toHaveLength(2);
    expect(page.textContent).toContain('No driving licence');
    expect(button('Seller').disabled).toBe(true);
    expect(button('Driver').disabled).toBe(false);
  });

  it('explains a taken tax ID in our words', async () => {
    const { page, applications, type, press, attachImage } = await setUp([]);
    applications.apply.mockRejectedValue(new ApiError(409, 'TAX_ID_TAKEN', 'raw'));

    await press('Driver');
    await type('tax_id', '12345678Z');
    await type('legal_name', 'Ana López');
    await attachImage();
    await press('Apply to be a driver');

    expect(page.querySelector('[role="alert"]')!.textContent).toContain(
      'already registered with this tax ID',
    );
  });
});
