import { TestBed } from '@angular/core/testing';
import { Alert, AlertsService } from './alerts.service';
import { FakeAlertsService } from './fake-alerts.service';
import { NotificationBell } from './notification-bell';
import { LiveNotifications, NotificationType } from '../notifications/live-notifications';

function alert(id: number, isRead: boolean): Alert {
  return {
    id,
    type: 'delivery_cancellation',
    entity: 'shipment',
    entity_id: id,
    message: `Shipment ${id} was cancelled while out for delivery`,
    is_read: isRead,
    created_at: '2026-12-17T10:30:00+01:00',
  };
}

/** Stand-in for the notifications socket: the test says when an alert is written. */
class FakeLiveNotifications {
  private readonly watchers: { types: readonly NotificationType[]; refresh: () => void }[] = [];

  watch(types: readonly NotificationType[], refresh: () => void): () => void {
    this.watchers.push({ types, refresh });
    return () => undefined;
  }

  push(type: NotificationType): void {
    for (const watcher of this.watchers) if (watcher.types.includes(type)) watcher.refresh();
  }
}

describe('NotificationBell', () => {
  let service: FakeAlertsService;
  let live: FakeLiveNotifications;

  async function render() {
    service = new FakeAlertsService();
    service.alerts = [alert(3, false), alert(2, false), alert(1, true)];
    live = new FakeLiveNotifications();
    await TestBed.configureTestingModule({
      imports: [NotificationBell],
      providers: [
        { provide: AlertsService, useValue: service },
        { provide: LiveNotifications, useValue: live },
      ],
    }).compileComponents();
    const fixture = TestBed.createComponent(NotificationBell);
    await fixture.whenStable();
    fixture.detectChanges();
    return { element: fixture.nativeElement as HTMLElement, fixture };
  }

  async function open(fixture: Awaited<ReturnType<typeof render>>['fixture']) {
    (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>('.bell')!.click();
    await fixture.whenStable();
    fixture.detectChanges();
  }

  it('shows the unread count on the bell', async () => {
    const { element } = await render();

    expect(element.querySelector('.count')!.textContent!.trim()).toBe('2');
    expect(element.querySelector('.bell')!.getAttribute('aria-label')).toBe('Alerts, 2 unread');
    expect(element.querySelector('.panel')).toBeNull();
  });

  it('counts a new alert as soon as the API writes it, without opening', async () => {
    const { element, fixture } = await render();
    service.alerts = [alert(4, false), ...service.alerts];

    live.push('alert.created');
    await fixture.whenStable();
    fixture.detectChanges();

    expect(element.querySelector('.count')!.textContent!.trim()).toBe('3');
  });

  it('shows no count when everything is read', async () => {
    const { element, fixture } = await render();
    service.alerts = [alert(1, true)];

    await open(fixture);

    expect(element.querySelector('.count')).toBeNull();
  });

  it('lists the alerts when opened, unread ones highlighted', async () => {
    const { element, fixture } = await render();

    await open(fixture);

    const items = element.querySelectorAll('.alert');
    expect(items.length).toBe(3);
    expect(items[0].textContent).toContain('Shipment 3 was cancelled');
    expect(items[0].classList).toContain('unread');
    expect(items[2].classList).not.toContain('unread');
    expect(items[2].querySelector('button')).toBeNull();
    expect(items[0].querySelector('time')!.textContent).toContain('17 Dec 2026, 10:30');
  });

  it('marks an alert as read and lowers the count', async () => {
    const { element, fixture } = await render();
    await open(fixture);

    element.querySelector<HTMLButtonElement>('.alert button')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(service.alerts.find(({ id }) => id === 3)!.is_read).toBe(true);
    expect(element.querySelector('.count')!.textContent!.trim()).toBe('1');
    expect(element.querySelectorAll('.alert.unread').length).toBe(1);
  });

  it('shows an error when marking fails and keeps the count', async () => {
    const { element, fixture } = await render();
    await open(fixture);
    vi.spyOn(service, 'markRead').mockRejectedValue(new Error('offline'));

    element.querySelector<HTMLButtonElement>('.alert button')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(element.querySelector('[role="alert"]')!.textContent).toContain(
      'could not be marked as read',
    );
    expect(element.querySelector('.count')!.textContent!.trim()).toBe('2');
  });

  it('says so when there are no alerts', async () => {
    const { element, fixture } = await render();
    service.alerts = [];

    await open(fixture);

    expect(element.querySelector('.empty')!.textContent).toContain('No alerts.');
  });

  it('closes with Escape', async () => {
    const { element, fixture } = await render();
    await open(fixture);

    element.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    fixture.detectChanges();

    expect(element.querySelector('.panel')).toBeNull();
  });
});
