import { TestBed } from '@angular/core/testing';
import { SignaturePad } from './signature-pad';

describe('SignaturePad', () => {
  const context = {
    fillRect: vi.fn(),
    beginPath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    stroke: vi.fn(),
  };

  beforeEach(() => {
    vi.clearAllMocks();
    // jsdom draws nothing on a canvas.
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(
      context as unknown as CanvasRenderingContext2D,
    );
    vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue(
      'data:image/jpeg;base64,AAAA',
    );
  });

  afterEach(() => vi.restoreAllMocks());

  async function render() {
    const fixture = TestBed.createComponent(SignaturePad);
    const signed: (string | null)[] = [];
    fixture.componentInstance.signed.subscribe((value) => signed.push(value));
    await fixture.whenStable();
    const element = fixture.nativeElement as HTMLElement;
    const canvas = element.querySelector('canvas')!;
    const clear = element.querySelector('button')!;
    return { fixture, signed, canvas, clear };
  }

  function pointer(type: string, x: number, y: number): Event {
    const event = new MouseEvent(type, { clientX: x, clientY: y, bubbles: true });
    return Object.assign(event, { pointerId: 1 });
  }

  it('reports the signature as a JPEG after each stroke', async () => {
    const { fixture, signed, canvas, clear } = await render();
    expect(clear.disabled).toBe(true);

    canvas.dispatchEvent(pointer('pointerdown', 10, 10));
    canvas.dispatchEvent(pointer('pointermove', 40, 20));
    canvas.dispatchEvent(pointer('pointerup', 40, 20));
    await fixture.whenStable();

    expect(HTMLCanvasElement.prototype.toDataURL).toHaveBeenCalledWith('image/jpeg', 0.8);
    expect(signed).toEqual(['data:image/jpeg;base64,AAAA']);
    expect(context.stroke).toHaveBeenCalled();
    expect(clear.disabled).toBe(false);
  });

  it('does not report a move without a pressed pointer', async () => {
    const { signed, canvas } = await render();
    canvas.dispatchEvent(pointer('pointermove', 40, 20));
    canvas.dispatchEvent(pointer('pointerup', 40, 20));
    expect(signed).toEqual([]);
    expect(context.stroke).not.toHaveBeenCalled();
  });

  it('reports null once the signature is cleared', async () => {
    const { fixture, signed, canvas, clear } = await render();
    canvas.dispatchEvent(pointer('pointerdown', 10, 10));
    canvas.dispatchEvent(pointer('pointerup', 10, 10));
    await fixture.whenStable();

    clear.click();
    await fixture.whenStable();

    expect(signed).toEqual(['data:image/jpeg;base64,AAAA', null]);
    expect(clear.disabled).toBe(true);
  });
});
