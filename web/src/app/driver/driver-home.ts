import { Component, inject } from '@angular/core';
import { Router } from '@angular/router';
import { AuthService } from '../auth/auth.service';

/** Home of the driver app (APP-01): today's route, still empty until APP-02. */
@Component({
  selector: 'app-driver-home',
  templateUrl: './driver-home.html',
  styleUrl: './driver-home.css',
})
export class DriverHome {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  protected readonly user = this.auth.user;

  protected async logout(): Promise<void> {
    await this.auth.logout();
    // Back to the driver app after the next login, not to the management web.
    await this.router.navigate(['/login'], { queryParams: { returnUrl: '/driver' } });
  }
}
