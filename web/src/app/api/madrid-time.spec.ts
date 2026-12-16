import { madridTimestamp } from './madrid-time';

describe('madridTimestamp', () => {
  it('uses +01:00 in winter, without fractions of a second', () => {
    expect(madridTimestamp(new Date('2026-12-11T10:46:00.750Z'))).toBe('2026-12-11T11:46:00+01:00');
  });

  it('uses +02:00 in summer', () => {
    expect(madridTimestamp(new Date('2026-07-01T10:46:05Z'))).toBe('2026-07-01T12:46:05+02:00');
  });

  it('starts the day at 00, not at 24', () => {
    expect(madridTimestamp(new Date('2026-12-15T23:00:00Z'))).toBe('2026-12-16T00:00:00+01:00');
  });
});
