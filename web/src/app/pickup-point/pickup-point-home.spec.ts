import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { FakeAuthService } from '../auth/fake-auth.service';
import { OPEN_QR_CAMERA } from '../driver/qr-scanner/qr-camera';
import { PickupPointHome } from './pickup-point-home';
import { PointParcel } from './pickup-point.service';

const PARCELS_URL = '/api/v1/pickup-point/parcels';
const HANDOVER_URL = '/api/v1/pickup-point/handover';

function parcel(id: number): PointParcel {
  return {
    id,
    tracking_code: `AMS-T${id}`,
    qr_code: `AMS-${id}`,
    recipient_name: `Customer ${id}`,
    recipient_phone: `60000000${id}`,
    arrived_at: '2026-12-16T10:15:00+01:00',
  };
}

describe('PickupPointHome', () => {
  let show: (code: string) => void;
  let fixture: ComponentFixture<PickupPointHome>;
  let element: HTMLElement;
  let http: HttpTestingController;

  beforeEach(async () => {
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
    };
    await TestBed.configureTestingModule({
      imports: [PickupPointHome],
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        { provide: AuthService, useClass: FakeAuthService },
        {
          provide: OPEN_QR_CAMERA,
          useValue: async (_video: unknown, onCode: (code: string) => void) => {
            show = onCode;
            return () => undefined;
          },
        },
      ],
    }).compileComponents();
    http = TestBed.inject(HttpTestingController);
    fixture = TestBed.createComponent(PickupPointHome);
    element = fixture.nativeElement;
  });

  afterEach(() => http.verify());

  async function load(parcels: PointParcel[]): Promise<void> {
    http.expectOne(PARCELS_URL).flush(parcels);
    await fixture.whenStable();
  }

  function button(text: string): HTMLButtonElement {
    const found = [...element.querySelectorAll('button')].find(
      (item) => item.textContent?.trim() === text,
    );
    if (!found) throw new Error(`No button "${text}"`);
    return found;
  }

  async function scan(code: string): Promise<void> {
    button('Scan parcel').click();
    await fixture.whenStable();
    show(code);
    await fixture.whenStable();
  }

  it('lists the parcels waiting at the point', async () => {
    await load([parcel(1), parcel(2)]);
    expect(element.textContent).toContain('2 parcels waiting to be collected');
    expect(element.textContent).toContain('Customer 1');
    expect(element.textContent).toContain('AMS-T2');
    expect(element.textContent).toContain('since 16/12 10:15');
  });

  it('says when no parcel is waiting', async () => {
    await load([]);
    expect(element.textContent).toContain('No parcels waiting');
    expect(element.textContent).not.toContain('Scan parcel');
  });

  it('hands over the scanned parcel once confirmed', async () => {
    await load([parcel(1), parcel(2)]);
    await scan('AMS-2');
    const dialog = element.querySelector('dialog')!;
    expect(dialog.open).toBe(true);
    expect(dialog.textContent).toContain('Customer 2');

    button('Confirm handover').click();
    const request = http.expectOne(HANDOVER_URL);
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({ qr_code: 'AMS-2' });
    request.flush({ id: 2, tracking_code: 'AMS-T2', status: 'delivered' });
    await fixture.whenStable();

    expect(dialog.open).toBe(false);
    expect(element.textContent).toContain('AMS-T2 handed over.');
    expect(element.textContent).toContain('1 parcel waiting to be collected');
    expect(element.textContent).not.toContain('Customer 2');
  });

  it('refuses a code that is not waiting at the point', async () => {
    await load([parcel(1)]);
    await scan('AMS-9');
    expect(element.querySelector('dialog')!.open).toBe(false);
    expect(element.textContent).toContain('AMS-9 is not waiting at this point.');
  });

  it('reads the list again when the handover fails', async () => {
    await load([parcel(1)]);
    await scan('AMS-1');
    button('Confirm handover').click();
    http
      .expectOne(HANDOVER_URL)
      .flush(
        { code: 'NOT_FOUND', message: 'Shipment not found' },
        { status: 404, statusText: 'Not Found' },
      );
    await fixture.whenStable();
    expect(element.textContent).toContain('That parcel is not waiting at this point.');
    http.expectOne(PARCELS_URL).flush([]);
    await fixture.whenStable();
    // The failed request settles through more promises than the stable check waits for.
    await new Promise((resolve) => setTimeout(resolve));
    await fixture.whenStable();
    expect(element.textContent).toContain('No parcels waiting');
  });

  it('explains an account that is not a pickup point', async () => {
    http
      .expectOne(PARCELS_URL)
      .flush(
        { code: 'PERMISSION_DENIED', message: 'Forbidden' },
        { status: 403, statusText: 'Forbidden' },
      );
    await fixture.whenStable();
    expect(element.textContent).toContain('not the user of an active pickup point');
  });
});
