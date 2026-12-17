import { ordersToCsv } from './orders-csv';
import { OrderRow } from './reports.service';

const ORDER: OrderRow = {
  id: 1,
  number: 'P-1',
  customer: { id: 3, name: 'Acme, "S.L."' },
  order_date: '2026-12-17',
  channel: 'phone',
  status: 'registered',
  base_cents: 1000,
  tax_cents: 210,
  total_cents: 1210,
};

describe('ordersToCsv', () => {
  it('writes a BOM, a header, ; as separator, decimal commas and CRLF', () => {
    const csv = ordersToCsv([ORDER]);
    expect(csv.startsWith('\uFEFFnumber;date;customer;channel;status;base;vat;total\r\n')).toBe(
      true,
    );
    expect(csv).toContain(
      '"P-1";2026-12-17;"Acme, ""S.L.""";phone;registered;10,00;2,10;12,10\r\n',
    );
  });

  it('neutralises cells that start like a formula', () => {
    const csv = ordersToCsv([{ ...ORDER, customer: { id: 1, name: '=HYPERLINK("x")' } }]);
    expect(csv).toContain(`"'=HYPERLINK(""x"")"`);
  });
});
