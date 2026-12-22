import { Message, MAX_BODY_LENGTH, MAX_SUBJECT_LENGTH } from './mail.service';
import { repliesOutside, replyDraft } from './reply';

const RECEIVED: Message = {
  id: 1,
  from: 'ana@amason.com',
  to: ['me@amason.com'],
  subject: 'Stock',
  sent_at: '2026-12-20T10:00:00+01:00',
  body: 'First line\nSecond line',
  read: true,
  attachments: [],
};

describe('replies', () => {
  it('answers the sender, quoting the message', () => {
    const draft = replyDraft(RECEIVED);

    expect(draft.to).toEqual(['ana@amason.com']);
    expect(draft.subject).toBe('Re: Stock');
    expect(draft.body).toContain('ana@amason.com wrote:\n> First line\n> Second line');
    expect(draft.body.startsWith('\n\n')).toBe(true);
    expect(repliesOutside(RECEIVED)).toBe(false);
  });

  it('writes to the same people after a message of the user', () => {
    const sent = { ...RECEIVED, read: undefined, to: ['shop@customer.test'] };

    expect(replyDraft(sent).to).toEqual(['shop@customer.test']);
    expect(repliesOutside(sent)).toBe(true);
  });

  it('answers an outside sender from the external page', () => {
    expect(repliesOutside({ ...RECEIVED, from: 'shop@customer.test' })).toBe(true);
  });

  it('does not repeat the prefix and keeps the limits of the API', () => {
    const long = {
      ...RECEIVED,
      subject: `RE: ${'x'.repeat(MAX_SUBJECT_LENGTH)}`,
      body: 'y'.repeat(MAX_BODY_LENGTH),
    };
    const draft = replyDraft(long);

    expect(draft.subject.startsWith('RE: x')).toBe(true);
    expect(draft.subject).toHaveLength(MAX_SUBJECT_LENGTH);
    expect(draft.body).toHaveLength(MAX_BODY_LENGTH);
  });
});
