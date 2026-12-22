import { Component, computed, inject } from '@angular/core';
import { toSignal } from '@angular/core/rxjs-interop';
import { NavigationEnd, Router, RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { filter, map } from 'rxjs';
import { AuthService } from '../auth/auth.service';
import { BrandLogo } from '../brand/brand-logo';
import { NotificationBell } from './alerts/notification-bell';
import { LiveNotifications } from './notifications/live-notifications';
import { AREAS, SECTIONS, Section } from './sections';

/** One side menu entry: a section, or an area whose sections are tabs. */
interface MenuEntry {
  readonly label: string;
  /** Where the entry goes: the section, or the first tab of the area. */
  readonly path: string;
  /** The tabs of an area; empty for a section. */
  readonly tabs: readonly Section[];
}

/**
 * Frame of the management web: header, a short side menu (PO decision, #403)
 * and the current section, with the tabs of its area on top.
 */
@Component({
  selector: 'app-management-layout',
  imports: [RouterOutlet, RouterLink, RouterLinkActive, BrandLogo, NotificationBell],
  // One notifications socket for the bell and every section of /app.
  providers: [LiveNotifications],
  templateUrl: './management-layout.html',
  styleUrl: './management-layout.css',
})
export class ManagementLayout {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);

  protected readonly user = this.auth.user;

  /** The menu entries the user may open: an area shows with one tab or more. */
  protected readonly menu = computed<readonly MenuEntry[]>(() => {
    const allowed = SECTIONS.filter(
      (section) => !section.hidden && this.auth.allowsAny(section.access),
    );
    const sections = allowed
      .filter((section) => !section.area)
      .map((section) => ({ label: section.label, path: section.path, tabs: [] }));
    const areas = AREAS.map(({ area, label }) => {
      const tabs = allowed.filter((section) => section.area === area);
      return { label, path: tabs[0]?.path ?? '', tabs };
    }).filter((entry) => entry.tabs.length > 0);
    return [...sections, ...areas];
  });

  private readonly url = toSignal(
    this.router.events.pipe(
      filter((event) => event instanceof NavigationEnd),
      map(() => this.router.url),
    ),
    { initialValue: this.router.url },
  );

  /** The first part of the URL after `/app`, which names the section. */
  private readonly currentPath = computed(() => this.url().split(/[?#]/)[0].split('/')[2] ?? '');

  /** The area entry of the current page, whose tabs show on top of it. */
  protected readonly currentArea = computed(() =>
    this.menu().find((entry) => entry.tabs.some((tab) => tab.path === this.currentPath())),
  );

  protected isActive(entry: MenuEntry): boolean {
    return entry === this.currentArea() || entry.path === this.currentPath();
  }

  protected async logout(): Promise<void> {
    await this.auth.logout();
    await this.router.navigateByUrl('/login');
  }
}
