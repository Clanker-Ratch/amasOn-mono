import { TestBed } from '@angular/core/testing';
import QRCode from 'qrcode';
import decodeQR from 'qr/decode.js';
import { OPEN_QR_CAMERA } from './qr-camera';
import { QrScanner } from './qr-scanner';

describe('QrScanner', () => {
  const closeCamera = vi.fn();
  const openCamera = vi.fn();
  let show: (code: string) => void;

  beforeEach(() => {
    vi.clearAllMocks();
    openCamera.mockImplementation(async (_video, onCode) => {
      show = onCode;
      return closeCamera;
    });
    TestBed.configureTestingModule({
      providers: [{ provide: OPEN_QR_CAMERA, useValue: openCamera }],
    });
  });

  afterEach(() => vi.useRealTimers());

  async function render() {
    const fixture = TestBed.createComponent(QrScanner);
    const scanned: string[] = [];
    fixture.componentInstance.scanned.subscribe((code) => scanned.push(code));
    await fixture.whenStable();
    return { fixture, scanned, element: fixture.nativeElement as HTMLElement };
  }

  it('reports a code once while it stays in front of the camera', async () => {
    const { scanned } = await render();
    vi.useFakeTimers();
    for (let frame = 0; frame < 100; frame++) {
      show('AMS-1');
      vi.advanceTimersByTime(50);
    }
    show('AMS-2');
    expect(scanned).toEqual(['AMS-1', 'AMS-2']);

    vi.advanceTimersByTime(2_000);
    show('AMS-2');
    expect(scanned).toEqual(['AMS-1', 'AMS-2', 'AMS-2']);
  });

  it('releases the camera when it closes', async () => {
    const { fixture } = await render();
    fixture.destroy();
    expect(closeCamera).toHaveBeenCalled();
  });

  it('releases the camera if it closed while the phone asked for permission', async () => {
    let allow!: (close: () => void) => void;
    openCamera.mockImplementation(() => new Promise((resolve) => (allow = resolve)));
    const fixture = TestBed.createComponent(QrScanner);
    fixture.detectChanges();
    fixture.destroy();
    allow(closeCamera);
    await Promise.resolve();
    await Promise.resolve();

    expect(closeCamera).toHaveBeenCalled();
  });

  it('explains a blocked camera and lets the driver try again', async () => {
    openCamera.mockRejectedValueOnce(new DOMException('', 'NotAllowedError'));
    const { fixture, element } = await render();
    expect(element.textContent).toContain('The camera is blocked');

    element.querySelector('button')!.click();
    await fixture.whenStable();
    expect(openCamera).toHaveBeenCalledTimes(2);
    expect(element.textContent).not.toContain('The camera is blocked');
  });
});

/** The label is drawn with `qrcode` and read with `qr`: they must agree. */
it('reads the QR code of our shipping labels', () => {
  const code = 'AMS-0123456789ABCDEF';
  const { modules } = QRCode.create(code, {});
  const scale = 6;
  const margin = 4;
  const side = (modules.size + margin * 2) * scale;
  const data = new Uint8ClampedArray(side * side * 4).fill(255);
  for (let y = 0; y < modules.size * scale; y++) {
    for (let x = 0; x < modules.size * scale; x++) {
      if (modules.get(Math.floor(y / scale), Math.floor(x / scale))) {
        data.fill(0, ...pixel(x + margin * scale, y + margin * scale));
      }
    }
  }

  expect(decodeQR({ width: side, height: side, data })).toBe(code);

  /** Start and end of the colour of one pixel, without its opacity. */
  function pixel(x: number, y: number): [number, number] {
    const start = (y * side + x) * 4;
    return [start, start + 3];
  }
});
