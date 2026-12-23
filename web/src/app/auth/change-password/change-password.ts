import { Component, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { errorMessage } from '../../api/api-error';
import { BrandLogo } from '../../brand/brand-logo';
import { AuthService } from '../auth.service';

/** Every account type changes its own password here (`POST /auth/password`). */
@Component({
  selector: 'app-change-password',
  imports: [ReactiveFormsModule, RouterLink, BrandLogo],
  template: `
    <main class="change-password">
      <form class="card" [formGroup]="form" (ngSubmit)="submit()">
        <h1><app-brand-logo /></h1>
        <h2 i18n>Change password</h2>
        <!-- Lets password managers know which account the new password is for. -->
        <input type="email" autocomplete="username" [value]="auth.user()?.email" readonly hidden />
        <label>
          <span i18n>Current password</span>
          <input type="password" formControlName="current" autocomplete="current-password" />
        </label>
        <label>
          <span i18n>New password (at least 10 characters)</span>
          <input type="password" formControlName="next" autocomplete="new-password" />
        </label>
        <label>
          <span i18n>Repeat the new password</span>
          <input type="password" formControlName="repeat" autocomplete="new-password" />
        </label>

        @if (error(); as message) {
          <p class="error" role="alert">{{ message }}</p>
        }
        @if (changed()) {
          <p role="status" i18n>Your password is changed.</p>
        }

        <button type="submit" [disabled]="busy()" i18n>Change password</button>
        <!-- The root opens the view of the account. -->
        <a routerLink="/" i18n>Back</a>
      </form>
    </main>
  `,
  styles: `
    .change-password {
      display: grid;
      min-height: 100vh;
      place-items: center;
      padding: 1rem;
    }
    form {
      display: grid;
      gap: 0.9rem;
      width: min(100%, 22rem);
    }
    label {
      display: grid;
      gap: 0.25rem;
    }
    h1,
    h2,
    p {
      margin: 0;
    }
    h1 {
      color: var(--brand);
    }
  `,
})
export class ChangePassword {
  protected readonly auth = inject(AuthService);

  // Limits follow the API, which validates again.
  protected readonly form = inject(NonNullableFormBuilder).group({
    current: ['', [Validators.required, Validators.maxLength(1024)]],
    next: ['', [Validators.required, Validators.minLength(10), Validators.maxLength(1024)]],
    repeat: ['', Validators.required],
  });
  protected readonly error = signal<string | null>(null);
  protected readonly changed = signal(false);
  protected readonly busy = signal(false);

  protected async submit(): Promise<void> {
    if (this.busy()) return;
    this.changed.set(false);
    const { current, next, repeat } = this.form.getRawValue();
    const refusal = this.refusal(next, repeat);
    if (refusal) {
      this.form.markAllAsTouched();
      this.error.set(refusal);
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.auth.changePassword(current, next);
      this.form.reset();
      this.changed.set(true);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not change the password. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  /** What to tell the user before asking the API, or null to ask it. */
  private refusal(next: string, repeat: string): string | null {
    const { current, next: chosen } = this.form.controls;
    if (current.invalid) return $localize`Write your current password.`;
    if (chosen.invalid) return $localize`The password needs at least 10 characters`;
    return next === repeat ? null : $localize`The new passwords do not match.`;
  }
}
