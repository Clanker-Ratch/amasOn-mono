import { formatSentAt, Message, MAX_BODY_LENGTH, MAX_SUBJECT_LENGTH } from './mail.service';

export const INTERNAL_DOMAIN = '@amason.com';

/** What a compose page starts with when it answers a message. */
export interface ReplyDraft {
  readonly to: readonly string[];
  readonly subject: string;
  readonly body: string;
}

/**
 * Who a reply goes to: the sender of a received message, or the same people
 * again for a message the user sent (only recipients have a read flag).
 */
function replyRecipients(message: Message): readonly string[] {
  return message.read === undefined ? message.to : [message.from];
}

/** Whether the reply belongs to the external compose page. */
export function repliesOutside(message: Message): boolean {
  return replyRecipients(message).some(
    (address) => !address.toLowerCase().endsWith(INTERNAL_DOMAIN),
  );
}

export function replyDraft(message: Message): ReplyDraft {
  const subject = /^re:/i.test(message.subject) ? message.subject : `Re: ${message.subject}`;
  const quoted = message.body
    .split('\n')
    .map((line) => `> ${line}`)
    .join('\n');
  // The answer is written above the quote.
  const body = $localize`\n\nOn ${formatSentAt(message.sent_at)}, ${message.from} wrote:\n${quoted}`;
  return {
    to: replyRecipients(message),
    subject: subject.slice(0, MAX_SUBJECT_LENGTH),
    body: body.slice(0, MAX_BODY_LENGTH),
  };
}
