import { Component, inject, input, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router } from '@angular/router';
import { errorMessage } from '../../api/api-error';
import { BrandLogo } from '../../brand/brand-logo';
import { AuthService, InvalidCredentialsError } from '../auth.service';

@Component({
  selector: 'app-login',
  imports: [ReactiveFormsModule, BrandLogo],
  templateUrl: './login.html',
  styleUrl: './login.css',
})
export class Login {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  /** Page to open after logging in, from the `returnUrl` query parameter. */
  readonly returnUrl = input<string | undefined>();

  protected readonly form = inject(NonNullableFormBuilder).group({
    email: ['', [Validators.required, Validators.email]],
    password: ['', Validators.required],
  });
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);

  protected async submit(): Promise<void> {
    if (this.form.invalid) {
      this.form.markAllAsTouched();
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      const { email, password } = this.form.getRawValue();
      await this.auth.login(email, password);
      await this.router.navigateByUrl(safeReturnUrl(this.returnUrl()));
    } catch (error) {
      this.error.set(
        error instanceof InvalidCredentialsError
          ? error.message
          : errorMessage(error, 'Could not log in. Try again.'),
      );
    } finally {
      this.busy.set(false);
    }
  }
}

/**
 * Only management pages or the driver app: the query parameter must not send
 * users elsewhere.
 */
function safeReturnUrl(url: string | undefined): string {
  return url && /^\/(app|driver)(\/|$|\?)/.test(url) ? url : '/app';
}
