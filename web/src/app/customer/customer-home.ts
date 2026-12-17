import { Component, inject } from '@angular/core';
import { RouterLink } from '@angular/router';
import { AuthService } from '../auth/auth.service';

/** Landing page of a customer account after login (ADR 0009). */
@Component({
  selector: 'app-customer-home',
  imports: [RouterLink],
  template: `
    <main class="page">
      <h1>My account</h1>
      <p>You are logged in as {{ user()?.email }}.</p>
      <a routerLink="/send">Send a parcel</a>
    </main>
  `,
})
export class CustomerHome {
  protected readonly user = inject(AuthService).user;
}
