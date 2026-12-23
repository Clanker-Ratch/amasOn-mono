import { ApiError, errorMessage } from './api-error';

describe('errorMessage', () => {
  const text = (code: string, message: string) =>
    errorMessage(new ApiError(400, code, message), 'fallback');

  it('uses the text of the code, not the one the API sent', () => {
    expect(text('ROLE_NAME_TAKEN', 'raw')).toBe(
      'A role with that name already exists in this department',
    );
  });

  it.each(['ORDER_POINTS_EQUAL', 'ORDER_POINT_UNAVAILABLE', 'ORDER_SHIPMENT_STARTED'])(
    'has its own text for the pickup point error %s',
    (code) => {
      expect(text(code, 'raw')).not.toBe('raw');
    },
  );

  it('shows the API message of a code it does not know', () => {
    expect(text('BRAND_NEW', 'Something new')).toBe('Something new');
  });

  it('says which recipient is unknown', () => {
    expect(text('UNKNOWN_RECIPIENT', 'ghost@amason.com is not an employee')).toBe(
      'A recipient is not an employee with a mailbox: ghost@amason.com',
    );
  });

  it.each([
    ['Invalid vehicle details', "Check the vehicle's details"],
    ['The trade name is at most 80 characters', 'at most 80 characters'],
    ['The notes has between 1 and 500 characters', 'between 1 and 500 characters'],
    ['The city is required', 'Fill in the required fields'],
  ])('explains the invalid request "%s"', (message, expected) => {
    expect(text('INVALID_REQUEST', message)).toContain(expected);
  });

  it('hides the technical text of a request the API could not read', () => {
    expect(text('INVALID_REQUEST', 'Invalid URL: Cannot parse `NaN` to a `u64`')).toBe(
      'Check the data and try again',
    );
  });

  it('uses the fallback when the API did not answer', () => {
    expect(errorMessage(new Error('offline'), 'fallback')).toBe('fallback');
  });
});
