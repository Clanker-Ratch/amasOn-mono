import { Component, inject } from '@angular/core';
import { AuthService } from '../../auth/auth.service';

@Component({
  selector: 'app-home',
  template: `
    <h1>Welcome</h1>
    <p>You are logged in as {{ user()?.email }}. Pick a section in the menu.</p>
  `,
})
export class Home {
  protected readonly user = inject(AuthService).user;
}
