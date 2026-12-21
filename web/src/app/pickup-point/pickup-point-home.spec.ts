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
const RECEIVE_URL = '/api/v1/pickup-point/receive';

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
    // jsdom draws nothing on a canvas.
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
      fillRect: vi.fn(),
      beginPath: vi.fn(),
      moveTo: vi.fn(),
      lineTo: vi.fn(),
      stroke: vi.fn(),
    } as unknown as CanvasRenderingContext2D);
    vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue(
      'data:image/jpeg;base64,AAAA',
    );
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

  /** The receiver types the ID and signs with one stroke. */
  async function sign(idNumber: string): Promise<void> {
    const dialog = element.querySelector('dialog')!;
    const input = dialog.querySelector('input')!;
    input.value = idNumber;
    input.dispatchEvent(new Event('input'));
    const canvas = dialog.querySelector('canvas')!;
    for (const type of ['pointerdown', 'pointermove', 'pointerup']) {
      canvas.dispatchEvent(
        Object.assign(new MouseEvent(type, { clientX: 5, clientY: 5 }), { pointerId: 1 }),
      );
    }
    await fixture.whenStable();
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
    expect(button('Confirm handover').disabled).toBe(true);
    await sign('12345678A');
    expect(dialog.textContent).toContain('the letter does not match');
    expect(button('Confirm handover').disabled).toBe(true);
    await sign('x1234567l');
    expect(button('Confirm handover').disabled).toBe(false);

    button('Confirm handover').click();
    const request = http.expectOne(HANDOVER_URL);
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({
      qr_code: 'AMS-2',
      receipt: { id_number: 'X1234567L', signature: 'data:image/jpeg;base64,AAAA' },
    });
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
    await sign('12345678Z');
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

  const measured = {
    drop_off_code: 'DROP-123',
    weight_grams: 500,
    length_cm: 20,
    width_cm: 15,
    height_cm: 10,
  };
  const changed = {
    result: 'price_changed',
    tracking_code: 'AMS-T123',
    quoted_cents: 290,
    real_cents: 590,
    difference_cents: 300,
  };

  function fill(control: string, value: string | number): void {
    const input = element.querySelector<HTMLInputElement>(`[formControlName="${control}"]`)!;
    input.value = String(value);
    input.dispatchEvent(new Event('input'));
  }

  async function measureParcel(): Promise<void> {
    await load([]);
    button('Receive prepaid parcel').click();
    await fixture.whenStable();
    button('Scan drop-off code').click();
    await fixture.whenStable();
    show(measured.drop_off_code);
    await fixture.whenStable();
    const { drop_off_code, ...dimensions } = measured;
    expect(
      element.querySelector<HTMLInputElement>('[formControlName="drop_off_code"]')?.value,
    ).toBe(drop_off_code);
    for (const [control, value] of Object.entries(dimensions)) fill(control, value);
  }

  it('sends the measurements, shows a recalculated price and prints the received label', async () => {
    await measureParcel();
    button('Check measurements').click();
    const quote = http.expectOne(RECEIVE_URL);
    expect(quote.request.method).toBe('POST');
    expect(quote.request.body).toEqual(measured);
    quote.flush(changed);
    await fixture.whenStable();
    expect(element.textContent).toContain('Recalculated price');
    expect(element.textContent).toContain('5.90');
    expect(element.textContent).toContain('3.00');
    expect(element.querySelector('.shipping-label')).toBeNull();

    button('Customer accepts').click();
    const confirm = http.expectOne(RECEIVE_URL);
    expect(confirm.request.body).toEqual({
      ...measured,
      customer_agrees: true,
      accepted_price_cents: 590,
    });
    confirm.flush({
      result: 'received',
      status: 'in_warehouse',
      tracking_code: 'AMS-T123',
      amount_cents: 590,
      extra_payment_cents: 300,
      payment_url: 'https://sandbox.example.test/checkout',
      refund_cents: 0,
      label: {
        tracking_code: 'AMS-T123',
        qr_code: 'DROP-123',
        recipient_name: 'Demo recipient',
        recipient_address: 'Calle Mayor 10',
        recipient_postal_code: '28001',
        recipient_city: 'Madrid',
        pickup_point: 'Demo pickup point',
        weight_grams: 500,
        length_cm: 20,
        width_cm: 15,
        height_cm: 10,
      },
    });
    await fixture.whenStable();
    await vi.waitFor(() =>
      expect(element.querySelector('.shipping-label img')?.getAttribute('src')).toMatch(
        /^data:image\/svg\+xml/,
      ),
    );
    expect(element.querySelector('.shipping-label')?.textContent).toContain('Demo recipient');
    expect(element.querySelector('a[href="https://sandbox.example.test/checkout"]')).not.toBeNull();
    const print = vi.spyOn(window, 'print').mockImplementation(() => undefined);
    button('Print label').click();
    expect(print).toHaveBeenCalledOnce();
    print.mockRestore();
  });

  it('shows a second quote if the tariff changed and lets the customer decline', async () => {
    await measureParcel();
    button('Check measurements').click();
    http.expectOne(RECEIVE_URL).flush(changed);
    await fixture.whenStable();

    button('Customer accepts').click();
    http.expectOne(RECEIVE_URL).flush({ ...changed, real_cents: 600, difference_cents: 310 });
    await fixture.whenStable();
    expect(element.textContent).toContain('6.00');
    expect(element.querySelector('.shipping-label')).toBeNull();

    button('Customer declines').click();
    const refused = http.expectOne(RECEIVE_URL);
    expect(refused.request.body).toEqual({ ...measured, customer_agrees: false });
    refused.flush({ result: 'declined', tracking_code: 'AMS-T123' });
    await fixture.whenStable();
    expect(element.textContent).toContain('was not received');
    expect(element.querySelector('.shipping-label')).toBeNull();
  });

  it('does not send invalid measured weight', async () => {
    await measureParcel();
    fill('weight_grams', 0);
    button('Check measurements').click();
    await fixture.whenStable();
    http.expectNone(RECEIVE_URL);
    expect(element.textContent).toContain('weight in whole grams');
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
