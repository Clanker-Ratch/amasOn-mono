import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { FakeAuthService } from '../auth/fake-auth.service';
import { CancelledShipment, DriverAlerts } from './driver-alerts.service';
import { DriverHome } from './driver-home';
import { DriverRoute, RouteStop } from './driver-route.service';
import { PositionSender, SenderStatus } from './position-sender.service';
import { OPEN_QR_CAMERA } from './qr-scanner/qr-camera';

const ROUTE_URL = '/api/v1/driver/todays-route';
const SIGNATURE = 'data:image/jpeg;base64,AAAA';

/** jsdom draws nothing on a canvas. */
function stubCanvas() {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    fillRect: vi.fn(),
    beginPath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    stroke: vi.fn(),
  } as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue(SIGNATURE);
}

function stop(order: number, change: Partial<RouteStop> = {}): RouteStop {
  return {
    id: 100 + order,
    order,
    type: 'delivery',
    status: 'pending',
    name: `Customer ${order}`,
    address: `Street ${order}`,
    postal_code: '29001',
    city: 'Málaga',
    phone: `60000000${order}`,
    qr_code: `AMS-${order}`,
    estimated_time: '2026-12-16T10:15:00+01:00',
    ...change,
  };
}

const CONFIRMED: DriverRoute = {
  id: 1,
  status: 'confirmed',
  vehicle: '1234LMN',
  stops: [stop(1), stop(2), stop(3, { type: 'pickup' })],
};
const STARTED: DriverRoute = { ...CONFIRMED, status: 'in_progress' };

describe('DriverHome', () => {
  const sender = { start: vi.fn(), status: signal<SenderStatus>('off') };
  const alerts = {
    start: vi.fn(),
    cancelled: signal<readonly CancelledShipment[]>([]),
    blocked: signal<ReadonlySet<string>>(new Set()),
    acknowledge: vi.fn(() => alerts.cancelled.update(([, ...rest]) => rest)),
  };
  const closeCamera = vi.fn();
  let show: (code: string) => void;
  let fixture: ComponentFixture<DriverHome>;
  let element: HTMLElement;
  let http: HttpTestingController;

  beforeEach(async () => {
    vi.clearAllMocks();
    // jsdom has the element but not its methods.
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
    };
    sender.status.set('off');
    alerts.cancelled.set([]);
    alerts.blocked.set(new Set());
    sessionStorage.clear();
    localStorage.clear();
    stubCanvas();
    await TestBed.configureTestingModule({
      imports: [DriverHome],
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        { provide: AuthService, useClass: FakeAuthService },
        {
          provide: OPEN_QR_CAMERA,
          useValue: async (_video: unknown, onCode: (code: string) => void) => {
            show = onCode;
            return closeCamera;
          },
        },
      ],
    })
      .overrideProvider(PositionSender, { useValue: sender })
      .overrideProvider(DriverAlerts, { useValue: alerts })
      .compileComponents();
    await TestBed.inject(AuthService).login('delivery@amason.com', 'secret');
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  async function render(route: DriverRoute | null) {
    fixture = TestBed.createComponent(DriverHome);
    element = fixture.nativeElement;
    fixture.detectChanges();
    http.expectOne(ROUTE_URL).flush(route);
    await settle();
  }

  async function settle() {
    // The answer goes through a few promises before it reaches the page.
    await new Promise((resolve) => setTimeout(resolve));
    await fixture.whenStable();
  }

  function button(text: string) {
    return [...element.querySelectorAll('button')].find((item) => item.textContent?.includes(text));
  }

  async function press(text: string) {
    button(text)!.click();
    await settle();
  }

  /** The receiver types the ID and signs with one stroke. */
  async function sign(idNumber: string) {
    const input = notice()!.querySelector('input')!;
    input.value = idNumber;
    input.dispatchEvent(new Event('input'));
    const canvas = notice()!.querySelector('canvas')!;
    for (const type of ['pointerdown', 'pointermove', 'pointerup']) {
      canvas.dispatchEvent(
        Object.assign(new MouseEvent(type, { clientX: 5, clientY: 5 }), { pointerId: 1 }),
      );
    }
    await settle();
  }

  function notice() {
    return element.querySelector<HTMLDialogElement>('dialog:not(.alarm)[open]');
  }

  function alarm() {
    return element.querySelector<HTMLDialogElement>('dialog.alarm[open]');
  }

  async function cancel(code: string) {
    alerts.blocked.update((codes) => new Set(codes).add(code));
    alerts.cancelled.update((list) => [...list, { shipment_id: 1, qr_code: code }]);
    await settle();
  }

  async function scan(code: string) {
    show(code);
    await settle();
  }

  it('asks to wait while there is no confirmed route, and checks again', async () => {
    await render(null);
    expect(element.querySelector('h1')?.textContent).toContain("Today's route");
    expect(element.textContent).toContain('delivery@amason.com');
    expect(element.textContent).toContain('No route yet');

    await press('Check again');
    http.expectOne(ROUTE_URL).flush(CONFIRMED);
    await settle();
    expect(element.textContent).toContain('Vehicle 1234LMN');
  });

  it('lists the stops in order with their details', async () => {
    await render(CONFIRMED);
    const stops = [...element.querySelectorAll('.stops > li')].map((item) => item.textContent);

    expect(stops).toHaveLength(3);
    expect(stops[0]).toContain('1. Customer 1');
    expect(stops[0]).toContain('Street 1, 29001 Málaga');
    expect(stops[0]).toContain('10:15');
    expect(stops[2]).toContain('Return pickup');
  });

  it('lets the driver start only when every parcel is on board', async () => {
    await render(CONFIRMED);
    expect(element.textContent).toContain('0 of 2');
    expect(button('Start route')).toBeUndefined();

    await press('Scan parcel');
    await scan('AMS-9');
    expect(element.querySelector('.result.wrong')?.textContent).toContain('not on your route');
    // The label of a return, which is still at the customer's.
    await scan('AMS-3');
    expect(element.querySelector('.result.wrong')?.textContent).toContain(
      'a return to pick up at stop 3',
    );
    expect(element.textContent).toContain('0 of 2');
    await scan('AMS-2');
    expect(element.textContent).toContain('1 of 2');
    expect(element.querySelector('app-qr-scanner')).not.toBeNull();
    expect(button('Start route')).toBeUndefined();
    expect(sender.start).not.toHaveBeenCalled();

    await scan('AMS-1');
    expect(element.querySelector('app-qr-scanner')).toBeNull();
    expect(closeCamera).toHaveBeenCalled();
    await press('Start route');
    const request = http.expectOne(`${ROUTE_URL}/start`);
    expect(request.request.body).toEqual({ scanned: ['AMS-1', 'AMS-2'] });
    request.flush(STARTED);
    await settle();
    expect(sender.start).toHaveBeenCalledExactlyOnceWith('1234LMN');
  });

  it('remembers the scanned parcels after a reload, only for the same route', async () => {
    await render(CONFIRMED);
    await press('Scan parcel');
    await scan('AMS-1');
    fixture.destroy();

    await render(CONFIRMED);
    expect(element.textContent).toContain('1 of 2');
    fixture.destroy();

    await render({ ...CONFIRMED, id: 2 });
    expect(element.textContent).toContain('0 of 2');
  });

  it('shows why the API refuses to start', async () => {
    await render({ ...CONFIRMED, stops: [stop(3, { type: 'pickup' })] });
    await press('Start route');
    http.expectOne(`${ROUTE_URL}/start`).flush(
      {
        code: 'LOAD_MISMATCH',
        message: 'The scanned parcels are not the ones on this route',
      },
      { status: 409, statusText: '' },
    );
    await settle();

    expect(element.querySelector('.error')?.textContent).toContain('not the ones on this route');
    expect(sender.start).not.toHaveBeenCalled();
  });

  it('only lets the driver work on the current stop', async () => {
    await render({ ...STARTED, stops: [stop(1, { status: 'done' }), stop(2), stop(4)] });
    const current = element.querySelector('.stops > [aria-current="step"]');
    expect(current?.textContent).toContain('2. Customer 2');
    expect(element.querySelectorAll('.stops > .locked')).toHaveLength(2);
    expect(sender.start).toHaveBeenCalledWith('1234LMN');

    await press('Scan parcel');
    await scan('AMS-4');
    expect(element.querySelector('.result.wrong')?.textContent).toContain('is for stop 4');
    await scan('AMS-9');
    expect(element.querySelector('.result.wrong')?.textContent).toContain('not on your route');
    expect(notice()).toBeNull();
    await scan('AMS-2');
    expect(element.querySelector('.result:not(.wrong)')?.textContent).toContain('for this stop');
    expect(element.querySelector('app-qr-scanner')).toBeNull();
    expect(notice()?.textContent).toContain('Deliver this parcel?');
    expect(notice()?.textContent).toContain('Customer 2');
  });

  it('closes the stop once the driver confirms it, and goes on to the next one', async () => {
    await render(STARTED);
    await press('Scan parcel');
    await scan('AMS-1');
    await press('Cancel');
    expect(notice()).toBeNull();
    expect(element.querySelector('[aria-current="step"]')?.textContent).toContain('Customer 1');

    await press('Scan parcel');
    await scan('AMS-1');
    await sign('12345678z');
    await press('Confirm delivery');
    const request = http.expectOne(`${ROUTE_URL}/stops/101/close`);
    expect(request.request.body).toEqual({
      result: 'done',
      qr_code: 'AMS-1',
      receipt: { id_number: '12345678Z', signature: SIGNATURE },
    });
    request.flush({ ...STARTED, stops: [stop(1, { status: 'done' }), stop(2)] });
    await settle();

    expect(notice()).toBeNull();
    expect(element.querySelector('.result:not(.wrong)')?.textContent).toContain(
      'Stop 1: Delivered',
    );
    expect(element.querySelector('.stops .badge.delivered')?.textContent).toContain('Delivered');
    expect(element.querySelector('[aria-current="step"]')?.textContent).toContain('Customer 2');
  });

  it('asks the receiver for a valid DNI or NIE and a signature before delivering', async () => {
    await render(STARTED);
    await press('Scan parcel');
    await scan('AMS-1');
    expect(notice()?.textContent).toContain("Receiver's DNI or NIE");
    expect(button('Confirm delivery')!.disabled).toBe(true);

    await sign('12345678A');
    expect(notice()?.textContent).toContain('the letter does not match');
    expect(button('Confirm delivery')!.disabled).toBe(true);

    await sign('12345678Z');
    expect(notice()?.textContent).not.toContain('the letter does not match');
    expect(button('Confirm delivery')!.disabled).toBe(false);
    await press('Clear signature');
    expect(button('Confirm delivery')!.disabled).toBe(true);
  });

  it('does not ask for a signature when leaving a parcel at a pickup point', async () => {
    await render({ ...STARTED, stops: [stop(1, { type: 'pickup_point' })] });
    await press('Scan parcel');
    await scan('AMS-1');
    expect(notice()?.querySelector('app-receipt-form')).toBeNull();
    await press('Confirm drop-off');
    const request = http.expectOne(`${ROUTE_URL}/stops/101/close`);
    expect(request.request.body).toEqual({ result: 'done', qr_code: 'AMS-1' });
    request.flush({ ...STARTED, stops: [stop(1, { type: 'pickup_point', status: 'done' })] });
    await settle();
  });

  it('goes on to the next stop when the current one cannot be completed', async () => {
    const pickup = stop(1, { type: 'pickup' });
    await render({ ...STARTED, stops: [pickup, stop(2)] });
    await press('Scan parcel');
    await press("Can't complete this stop");
    expect(element.querySelector('app-qr-scanner')).toBeNull();
    expect(notice()?.textContent).toContain('stop 1');
    await press('Nobody was there');
    const request = http.expectOne(`${ROUTE_URL}/stops/101/close`);
    expect(request.request.body).toEqual({ result: 'failed', reason: 'absent' });
    request.flush({ ...STARTED, stops: [{ ...pickup, status: 'failed' }, stop(2)] });
    await settle();

    expect(notice()).toBeNull();
    expect(element.querySelector('.result.wrong')?.textContent).toContain('Stop 1: Not completed');
    expect(element.querySelector('.badge.incident')?.textContent).toContain('Not completed');
    expect(element.querySelector('[aria-current="step"]')?.textContent).toContain('Customer 2');
  });

  it('asks for each type of stop in its own words', async () => {
    await render({ ...STARTED, stops: [stop(1, { type: 'pickup' })] });
    await press('Scan parcel');
    await scan('AMS-1');
    expect(notice()?.textContent).toContain('Pick up this return?');
    fixture.destroy();

    // A pickup point without a parcel has nothing to scan.
    await render({ ...STARTED, stops: [stop(1, { type: 'pickup_point', qr_code: null })] });
    expect(button('Scan parcel')).toBeUndefined();
    await press('Confirm drop-off');
    expect(notice()?.textContent).toContain('Leave this parcel here?');
  });

  it('keeps the stop open when the API refuses to close it', async () => {
    await render(STARTED);
    await press('Scan parcel');
    await scan('AMS-1');
    await sign('X1234567L');
    await press('Confirm delivery');
    http
      .expectOne(`${ROUTE_URL}/stops/101/close`)
      .flush({ code: 'NOT_FOUND', message: 'Stop not found' }, { status: 404, statusText: '' });
    await settle();

    expect(notice()).toBeNull();
    expect(element.querySelector('.error')?.textContent).toContain(
      'It does not exist or you cannot see it',
    );
    expect(element.querySelector('[aria-current="step"]')?.textContent).toContain('Customer 1');
  });

  it('listens for urgent alerts once there is a route', async () => {
    await render(null);
    expect(alerts.start).not.toHaveBeenCalled();
    fixture.destroy();
    await render(CONFIRMED);
    expect(alerts.start).toHaveBeenCalled();
  });

  it('shows a cancellation full screen, over everything, until the driver reads it', async () => {
    await render(STARTED);
    await press('Scan parcel');
    await scan('AMS-1');
    expect(notice()).not.toBeNull();

    await cancel('AMS-2');
    expect(alarm()?.textContent).toContain('Order cancelled');
    expect(alarm()?.textContent).toContain('Stop 2: Customer 2');
    expect(alarm()?.textContent).toContain('AMS-2');
    expect(notice()).toBeNull();
    expect(element.querySelector('app-qr-scanner')).toBeNull();

    // The cancelled stop leaves the route, so it is read again.
    await press('Understood');
    http.expectOne(ROUTE_URL).flush({ ...STARTED, stops: [stop(1)] });
    await settle();
    expect(alarm()).toBeNull();
    expect(alerts.acknowledge).toHaveBeenCalledOnce();
    expect(element.textContent).not.toContain('Customer 2');
  });

  it('never accepts the QR code of a cancelled parcel', async () => {
    await render(STARTED);
    await cancel('AMS-1');
    await press('Understood');
    // The API has not removed the stop yet: the app still refuses the parcel.
    http.expectOne(ROUTE_URL).flush(STARTED);
    await settle();

    await press('Scan parcel');
    await scan('AMS-1');
    expect(element.querySelector('.result.wrong')?.textContent).toContain(
      'AMS-1 was cancelled. Do not deliver it.',
    );
    expect(notice()).toBeNull();
  });

  it('warns when the location is not being sent', async () => {
    await render(STARTED);
    sender.status.set('sending');
    await settle();
    expect(element.querySelector('.location')?.textContent).toContain('Sending your location');
    sender.status.set('blocked');
    await settle();
    expect(element.querySelector('.location.error')?.textContent).toContain('Location is blocked');
  });

  it('explains it to an employee who is not a driver', async () => {
    fixture = TestBed.createComponent(DriverHome);
    element = fixture.nativeElement;
    fixture.detectChanges();
    http
      .expectOne(ROUTE_URL)
      .flush({ code: 'PERMISSION_DENIED', message: 'Forbidden' }, { status: 403, statusText: '' });
    await settle();

    expect(element.textContent).toContain('no driver role');
    expect(element.textContent).not.toContain('No route yet');
  });

  it('logs out and opens the login page without a returnUrl', async () => {
    await render(null);
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    await press('Log out');

    expect(TestBed.inject(AuthService).user()).toBeNull();
    expect(navigate).toHaveBeenCalledWith(['/login']);
  });
});
