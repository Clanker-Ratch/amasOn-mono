import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { FakeAuthService } from '../auth/fake-auth.service';
import { DriverHome } from './driver-home';

describe('DriverHome', () => {
  async function render() {
    sessionStorage.clear();
    await TestBed.configureTestingModule({
      imports: [DriverHome],
      providers: [provideRouter([]), { provide: AuthService, useClass: FakeAuthService }],
    }).compileComponents();
    await TestBed.inject(AuthService).login('delivery@amason.com', 'secret');
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const fixture = TestBed.createComponent(DriverHome);
    await fixture.whenStable();
    return { element: fixture.nativeElement as HTMLElement, fixture, navigate };
  }

  it("shows the driver's account and an empty route", async () => {
    const { element } = await render();

    expect(element.querySelector('h1')?.textContent).toContain("Today's route");
    expect(element.textContent).toContain('delivery@amason.com');
    expect(element.textContent).toContain('No route yet');
  });

  it('logs out and opens the login page, ready to come back to the driver app', async () => {
    const { element, fixture, navigate } = await render();

    element.querySelector<HTMLButtonElement>('button')!.click();
    await fixture.whenStable();

    expect(TestBed.inject(AuthService).user()).toBeNull();
    expect(navigate).toHaveBeenCalledWith(['/login'], { queryParams: { returnUrl: '/driver' } });
  });
});
