import { Component, inject, input, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { ApiError, errorMessage } from '../../api/api-error';
import { BrandLogo } from '../../brand/brand-logo';
import { AuthService } from '../auth.service';
import { homeUrl } from '../home-url';
import { safeReturnUrl } from '../safe-return-url';

/** Customer registration (PUB-03): buying and sending a parcel need an account. */
@Component({
  selector: 'app-register',
  imports: [ReactiveFormsModule, RouterLink, BrandLogo],
  templateUrl: './register.html',
  styleUrl: './register.css',
})
export class Register {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  /** Page to open after registering, from the `returnUrl` query parameter. */
  readonly returnUrl = input<string | undefined>();

  // Limits follow the API, which validates again.
  protected readonly form = inject(NonNullableFormBuilder).group({
    type: ['individual' as 'individual' | 'company', Validators.required],
    name: ['', [Validators.required, Validators.maxLength(80)]],
    last_name: ['', Validators.maxLength(120)],
    tax_id: ['', [Validators.required, Validators.maxLength(15)]],
    phone: ['', Validators.maxLength(20)],
    email: ['', [Validators.required, Validators.email, Validators.maxLength(150)]],
    password: ['', [Validators.required, Validators.minLength(10), Validators.maxLength(1024)]],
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
      const { last_name, phone, ...rest } = this.form.getRawValue();
      const user = await this.auth.register({
        ...rest,
        ...(last_name.trim() && { last_name: last_name.trim() }),
        ...(phone.trim() && { phone: phone.trim() }),
      });
      await this.router.navigateByUrl(safeReturnUrl(this.returnUrl()) ?? homeUrl(user));
    } catch (error) {
      this.error.set(
        error instanceof ApiError && error.status === 409
          ? $localize`An account with these details already exists. Try logging in.`
          : errorMessage(error, $localize`Could not create the account. Try again.`),
      );
    } finally {
      this.busy.set(false);
    }
  }
}
