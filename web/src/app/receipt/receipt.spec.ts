import { normalizeIdNumber, validIdNumber } from './receipt';

describe('validIdNumber', () => {
  it('accepts a DNI or NIE with the right letter', () => {
    for (const id of [
      '12345678Z',
      '00000000T',
      'X1234567L',
      'Y1234567X',
      'Z1234567R',
      ' 12345678-z ',
    ]) {
      expect(validIdNumber(id), id).toBe(true);
    }
  });

  it('rejects a wrong letter or shape', () => {
    for (const id of ['12345678A', '1234567Z', '123456789', 'W1234567L', '']) {
      expect(validIdNumber(id), id).toBe(false);
    }
  });

  it('normalizes what the receiver types', () => {
    expect(normalizeIdNumber(' x-1234567 l ')).toBe('X1234567L');
  });
});
