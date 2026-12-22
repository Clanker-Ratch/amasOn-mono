import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../auth.service';
import { ChangePassword } from './change-password';

describe('ChangePassword', () => {
  const changePassword = vi.fn();

  beforeEach(() => {
    changePassword.mockReset().mockResolvedValue(undefined);
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        {
          provide: AuthService,
          useValue: { user: () => ({ email: 'ana@amason.com' }), changePassword },
        },
      ],
    });
  });

  async function fill(current: string, next: string, repeat: string) {
    const fixture = TestBed.createComponent(ChangePassword);
    fixture.detectChanges();
    const page = fixture.nativeElement as HTMLElement;
    for (const [name, value] of Object.entries({ current, next, repeat })) {
      const input = page.querySelector<HTMLInputElement>(`[formControlName="${name}"]`)!;
      input.value = value;
      input.dispatchEvent(new Event('input'));
    }
    page.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();
    const text = (selector: string) => page.querySelector(selector)?.textContent?.trim();
    return { page, alert: text('[role="alert"]'), status: text('[role="status"]') };
  }

  it('changes the password and empties the form', async () => {
    const { page, status } = await fill('old password', 'a new password', 'a new password');

    expect(changePassword).toHaveBeenCalledWith('old password', 'a new password');
    expect(status).toBe('Your password is changed.');
    expect(page.querySelector<HTMLInputElement>('[formControlName="next"]')!.value).toBe('');
  });

  it.each([
    ['', 'a new password', 'a new password', 'Write your current password.'],
    ['old password', 'short', 'short', 'The password needs at least 10 characters'],
    ['old password', 'a new password', 'another one!', 'The new passwords do not match.'],
  ])('refuses %j, %j, %j without asking the API', async (current, next, repeat, message) => {
    const { alert } = await fill(current, next, repeat);

    expect(alert).toBe(message);
    expect(changePassword).not.toHaveBeenCalled();
  });

  it('says that the current password is wrong', async () => {
    changePassword.mockRejectedValue(new ApiError(422, 'WRONG_PASSWORD', 'wrong'));
    const { alert, status } = await fill('bad password', 'a new password', 'a new password');

    expect(alert).toBe('The current password is not correct');
    expect(status).toBeUndefined();
  });
});
