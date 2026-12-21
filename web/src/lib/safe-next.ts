/**
 * Where a page that sends the browser on by itself may go: only to a page
 * of this same server.
 */

/** `next` when it is a path on this server, else `/`: the page goes on
 * there by itself, so it must never lead to another site (`//evil.example`
 * is another site to a browser). */
export function safeNext(next: string | undefined) {
  return next && next.startsWith('/') && !/^\/[/\\]/.test(next) ? next : '/';
}
