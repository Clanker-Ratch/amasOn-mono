const madridParts = new Intl.DateTimeFormat('en-GB', {
  timeZone: 'Europe/Madrid',
  year: 'numeric',
  month: '2-digit',
  day: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
  hourCycle: 'h23',
  timeZoneName: 'longOffset',
});

/**
 * The date format of the API: ISO 8601 with seconds and the Madrid offset,
 * such as `2026-12-11T11:46:00+01:00`, wherever the phone thinks it is.
 */
export function madridTimestamp(date: Date): string {
  const part = Object.fromEntries(
    madridParts.formatToParts(date).map(({ type, value }) => [type, value]),
  );
  const offset = part['timeZoneName'].replace('GMT', '');
  return (
    `${part['year']}-${part['month']}-${part['day']}` +
    `T${part['hour']}:${part['minute']}:${part['second']}${offset}`
  );
}
