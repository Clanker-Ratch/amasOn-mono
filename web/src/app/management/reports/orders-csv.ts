import { OrderRow } from './reports.service';

const HEADER = ['number', 'date', 'customer', 'channel', 'status', 'base', 'vat', 'total'];

/** Cents as an amount with a decimal comma, which Spanish-locale Excel reads. */
function euros(cents: number): string {
  return (cents / 100).toFixed(2).replace('.', ',');
}

/** Quotes a text cell and neutralises formulas (`=`, `+`, `-`, `@`), since names are free text. */
function text(value: string): string {
  const safe = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
  return `"${safe.replaceAll('"', '""')}"`;
}

/**
 * The orders as CSV for Spanish-locale Excel: UTF-8 with BOM, `;` as
 * separator, decimal comma and CRLF line endings (the same as the billing
 * export in DOC-03).
 */
export function ordersToCsv(orders: readonly OrderRow[]): string {
  const rows = orders.map((order) =>
    [
      text(order.number),
      order.order_date,
      text(order.customer.name),
      order.channel,
      order.status,
      euros(order.base_cents),
      euros(order.tax_cents),
      euros(order.total_cents),
    ].join(';'),
  );
  return '\uFEFF' + [HEADER.join(';'), ...rows].join('\r\n') + '\r\n';
}
