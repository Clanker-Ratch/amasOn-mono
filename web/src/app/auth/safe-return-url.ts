/**
 * Only pages of this app: the query parameter must not send users elsewhere.
 * Anything else is ignored and the user's home area opens.
 */
export function safeReturnUrl(url: string | undefined): string | undefined {
  return url && /^\/(app|driver|send|account|customer|help|store|collaborate)(\/|$|\?)/.test(url)
    ? url
    : undefined;
}
