import { Component, inject, input, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { errorMessage } from '../../api/api-error';
import { BrandLogo } from '../../brand/brand-logo';
import { AuthService, InvalidCredentialsError } from '../auth.service';
import { canOpen, homeUrl } from '../home-url';
import { safeReturnUrl } from '../safe-return-url';

@Component({
  selector: 'app-login',
  imports: [ReactiveFormsModule, RouterLink, BrandLogo],
  templateUrl: './login.html',
  styleUrl: './login.css',
})
export class Login {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  /** Page to open after logging in, from the `returnUrl` query parameter. */
  readonly returnUrl = input<string | undefined>();

  protected readonly form = inject(NonNullableFormBuilder).group({
    // Staff use their user name (#551), so an address is not required.
    email: ['', [Validators.required, Validators.maxLength(150)]],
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
      const user = await this.auth.login(email, password);
      const returnUrl = safeReturnUrl(this.returnUrl());
      await this.router.navigateByUrl(
        returnUrl && canOpen(user, returnUrl) ? returnUrl : homeUrl(user),
      );
    } catch (error) {
      this.error.set(
        error instanceof InvalidCredentialsError
          ? error.message
          : errorMessage(error, $localize`Could not log in. Try again.`),
      );
    } finally {
      this.busy.set(false);
    }
  }
}
