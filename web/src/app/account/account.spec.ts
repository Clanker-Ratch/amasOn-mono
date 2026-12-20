import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { Account } from './account';

describe('Account', () => {
  it('links the customer to what they can do', () => {
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        {
          provide: AuthService,
          useValue: { user: () => ({ email: 'a@b.test' }), logout: vi.fn() },
        },
      ],
    });
    const fixture = TestBed.createComponent(Account);
    fixture.detectChanges();
    const links = [...(fixture.nativeElement as HTMLElement).querySelectorAll('a')].map((a) =>
      a.getAttribute('href'),
    );

    expect(links).toEqual([
      '/es/',
      '/send',
      '/store',
      '/store/cart',
      '/pickup-points',
      '/help',
      '/collaborate',
    ]);
  });
});
