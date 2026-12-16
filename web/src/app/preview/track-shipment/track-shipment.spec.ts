import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { TrackShipment } from './track-shipment';

describe('TrackShipment', () => {
  async function render(code?: string) {
    await TestBed.configureTestingModule({
      imports: [TrackShipment],
      providers: [provideRouter([])],
    }).compileComponents();
    const fixture = TestBed.createComponent(TrackShipment);
    fixture.componentRef.setInput('code', code);
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  it('shows the status and history of a known code', async () => {
    const element = await render('ams-100001');

    expect(element.querySelector('[data-testid="status"]')?.textContent).toContain(
      'Out for delivery',
    );
    expect(element.querySelectorAll('.timeline li')).toHaveLength(5);
  });

  it('never shows the recipient name or address', async () => {
    const element = await render('AMS-100001');

    expect(element.textContent).not.toContain('Laura');
    expect(element.textContent).not.toContain('Olive Avenue');
  });

  it('reports an unknown code', async () => {
    const element = await render('AMS-999999');

    expect(element.querySelector('[role="alert"]')?.textContent).toContain('AMS-999999');
  });
});
