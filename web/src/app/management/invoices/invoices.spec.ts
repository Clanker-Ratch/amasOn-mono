import { TestBed } from '@angular/core/testing';
import { DocumentsService } from '../documents/documents.service';
import { Invoices } from './invoices';
import { GroupedInvoice, InvoiceRow, InvoicesService, UnbilledNote } from './invoices.service';

const NOTES: UnbilledNote[] = [
  {
    id: 1,
    number: 'AL-1',
    order_id: 1,
    order_number: 'P-1',
    delivery_date: '2026-12-10',
    total_cents: 4150,
  },
  {
    id: 2,
    number: 'AL-2',
    order_id: 2,
    order_number: 'P-2',
    delivery_date: null,
    total_cents: 2420,
  },
];

const ROW: InvoiceRow = {
  id: 1,
  number: 'F26-0000',
  customer_id: 1,
  customer_name: 'Acme',
  issue_date: '2026-12-18',
  due_date: '2027-01-17',
  total_cents: 6570,
  status: 'pending',
  delivery_notes: 2,
};

describe('Invoices', () => {
  const issue = vi.fn<(invoice: GroupedInvoice) => Promise<unknown>>();
  const list = vi.fn();

  async function open() {
    issue.mockResolvedValue({ id: 5, name: 'Invoice F26-0000.pdf' });
    list.mockResolvedValue([ROW]);
    TestBed.configureTestingModule({
      providers: [
        {
          provide: InvoicesService,
          useValue: { unbilled: () => Promise.resolve(NOTES), issue, list },
        },
        { provide: DocumentsService, useValue: { download: vi.fn() } },
      ],
    });
    const fixture = TestBed.createComponent(Invoices);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  function type(root: HTMLElement, name: string, value: string) {
    const input = root.querySelector<HTMLInputElement>(`[name=${name}]`)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  }

  it('lists the invoices with their status', async () => {
    const fixture = await open();
    expect(fixture.nativeElement.textContent).toContain('Acme');
    expect(fixture.nativeElement.textContent).toContain('pending');
  });

  it('groups the picked delivery notes of a customer in one invoice', async () => {
    const fixture = await open();
    const root: HTMLElement = fixture.nativeElement;
    type(root, 'customer', '1');
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();

    const boxes = root.querySelectorAll<HTMLInputElement>('input[type=checkbox]');
    boxes[0].click();
    boxes[1].click();
    fixture.detectChanges();
    expect(root.querySelector('.total')!.textContent).toContain('65.70');

    expect(root.querySelector('input[name=number]')).toBeNull();
    root.querySelectorAll('form')[1].dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();

    expect(issue).toHaveBeenCalledWith(
      expect.objectContaining({ customer_id: 1, delivery_note_ids: [1, 2] }),
    );
    expect(root.textContent).toContain('Invoice issued');
  });
});
