import { Component, computed, inject } from '@angular/core';
import { Router, RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { BrandLogo } from '../brand/brand-logo';
import { NotificationBell } from './alerts/notification-bell';
import { SECTIONS } from './sections';

/** Frame of the management web: header, side menu and the current section. */
@Component({
  selector: 'app-management-layout',
  imports: [RouterOutlet, RouterLink, RouterLinkActive, BrandLogo, NotificationBell],
  templateUrl: './management-layout.html',
  styleUrl: './management-layout.css',
})
export class ManagementLayout {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  protected readonly user = this.auth.user;
  /** Only the sections the user may open. */
  protected readonly sections = computed(() => {
    return SECTIONS.filter((section) => this.auth.allows(section.access));
  });

  protected async logout(): Promise<void> {
    await this.auth.logout();
    await this.router.navigateByUrl('/login');
  }
}
