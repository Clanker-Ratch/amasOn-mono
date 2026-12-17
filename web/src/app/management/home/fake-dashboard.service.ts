import { Injectable } from '@angular/core';
import { Dashboard, DashboardService } from './dashboard.service';

/** An empty day, for tests of other pages that pass through the home page. */
@Injectable()
export class FakeDashboardService extends DashboardService {
  async today(): Promise<Dashboard> {
    return { date: '2026-12-17', pending: [] };
  }
}
