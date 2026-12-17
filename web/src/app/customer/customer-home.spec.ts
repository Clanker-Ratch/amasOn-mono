import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { FakeAuthService } from '../auth/fake-auth.service';
import { CustomerHome } from './customer-home';

describe('CustomerHome', () => {
  it('links to sending a parcel', async () => {
    sessionStorage.clear();
    await TestBed.configureTestingModule({
      imports: [CustomerHome],
      providers: [provideRouter([]), { provide: AuthService, useClass: FakeAuthService }],
    }).compileComponents();
    const fixture = TestBed.createComponent(CustomerHome);
    await fixture.whenStable();
    const link = (fixture.nativeElement as HTMLElement).querySelector('a')!;
    expect(link.getAttribute('href')).toBe('/send');
  });
});
