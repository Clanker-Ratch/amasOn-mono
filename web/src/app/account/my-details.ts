import { Component, inject, signal } from '@angular/core';
import {
  AbstractControl,
  NonNullableFormBuilder,
  ReactiveFormsModule,
  Validators,
} from '@angular/forms';
import { errorMessage } from '../api/api-error';
import { StoreOrdersService } from '../public/store/store-orders.service';
import { AccountService, CustomerProfile } from './account.service';

/** Something other than spaces. */
const NOT_BLANK = Validators.pattern(/\S/);

/**
 * The customer's details and delivery address, to see and change, in
 * *My account*. They are saved apart: a new customer may have no address yet.
 */
@Component({
  selector: 'app-my-details',
  imports: [ReactiveFormsModule],
  template: `
    <h2 i18n>My details</h2>
    @if (failed()) {
      <p class="error" role="alert" i18n>Could not load your details. Try again later.</p>
    } @else if (profile(); as profile) {
      <form class="card details" [formGroup]="details" (ngSubmit)="saveDetails()">
        <p class="hint" i18n>
          Email {{ profile.email }} · Tax ID {{ profile.tax_id }}. Ask us to change these.
        </p>
        <label>
          <span i18n>Name</span>
          <input type="text" formControlName="name" autocomplete="given-name" />
        </label>
        <label>
          <span i18n>Last name (optional)</span>
          <input type="text" formControlName="last_name" autocomplete="family-name" />
        </label>
        <label>
          <span i18n>Phone (optional)</span>
          <input type="tel" formControlName="phone" autocomplete="tel" />
        </label>
        <button type="submit" [disabled]="busy()" i18n>Save details</button>
      </form>

      <form class="card address" [formGroup]="address" (ngSubmit)="saveAddress()">
        <h3 i18n>Delivery address</h3>
        <label>
          <span i18n>Address</span>
          <input type="text" formControlName="address" autocomplete="street-address" />
        </label>
        <label>
          <span i18n>Postal code</span>
          <input
            type="text"
            formControlName="postal_code"
            inputmode="numeric"
            autocomplete="postal-code"
          />
        </label>
        <label>
          <span i18n>City</span>
          <input type="text" formControlName="city" autocomplete="address-level2" />
        </label>
        <button type="submit" [disabled]="busy()" i18n>Save address</button>
      </form>

      @if (error(); as message) {
        <p class="error" role="alert">{{ message }}</p>
      }
      @if (saved(); as message) {
        <p role="status">{{ message }}</p>
      }
    } @else {
      <p class="hint" i18n>Loading your details…</p>
    }
  `,
  styles: `
    h2 {
      margin: 1.75rem 0 0.75rem;
      color: var(--brand-dark);
    }
    h3 {
      margin: 0;
      font-size: 1rem;
    }
    form {
      display: grid;
      gap: 0.75rem;
      max-width: 36rem;
    }
    form p {
      margin: 0;
      overflow-wrap: anywhere;
    }
    label {
      display: grid;
      gap: 0.25rem;
    }
    button {
      justify-self: start;
    }
  `,
})
export class MyDetails {
  private readonly account = inject(AccountService);
  private readonly store = inject(StoreOrdersService);
  private readonly fb = inject(NonNullableFormBuilder);

  protected readonly profile = signal<CustomerProfile | null>(null);
  protected readonly failed = signal(false);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly saved = signal<string | null>(null);

  protected readonly details = this.fb.group({
    name: ['', [Validators.required, Validators.maxLength(80), NOT_BLANK]],
    last_name: ['', [Validators.maxLength(120)]],
    phone: ['', [Validators.maxLength(20)]],
  });
  protected readonly address = this.fb.group({
    address: ['', [Validators.required, Validators.maxLength(200), NOT_BLANK]],
    postal_code: ['', [Validators.required, Validators.pattern(/^\s*\d{5}\s*$/)]],
    city: ['', [Validators.required, Validators.maxLength(80), NOT_BLANK]],
  });

  constructor() {
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const [profile, address] = await Promise.all([this.account.profile(), this.store.address()]);
      this.show(profile);
      this.address.setValue({
        address: address.address ?? '',
        postal_code: address.postal_code ?? '',
        city: address.city ?? '',
      });
    } catch {
      this.failed.set(true);
    }
  }

  private show(profile: CustomerProfile): void {
    this.profile.set(profile);
    this.details.setValue({
      name: profile.name,
      last_name: profile.last_name ?? '',
      phone: profile.phone ?? '',
    });
  }

  protected async saveDetails(): Promise<void> {
    if (this.details.invalid) {
      this.refuse(this.details, $localize`Write your name. A phone has at most 20 characters.`);
      return;
    }
    const { name, last_name, phone } = this.details.getRawValue();
    await this.save($localize`Your details are saved.`, async () => {
      this.show(
        await this.account.saveProfile({
          name: name.trim(),
          last_name: last_name.trim() || null,
          phone: phone.trim() || null,
        }),
      );
    });
  }

  protected async saveAddress(): Promise<void> {
    if (this.address.invalid) {
      this.refuse(
        this.address,
        $localize`Complete the address, a 5-digit postal code and the city.`,
      );
      return;
    }
    const { address, postal_code, city } = this.address.getRawValue();
    await this.save($localize`Your address is saved.`, async () => {
      await this.store.saveAddress({
        address: address.trim(),
        postal_code: postal_code.trim(),
        city: city.trim(),
      });
    });
  }

  private refuse(form: AbstractControl, message: string): void {
    form.markAllAsTouched();
    this.saved.set(null);
    this.error.set(message);
  }

  private async save(done: string, action: () => Promise<void>): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    this.saved.set(null);
    try {
      await action();
      this.saved.set(done);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not save the changes. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }
}
