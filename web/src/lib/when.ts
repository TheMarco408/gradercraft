/** A recorded time (an ISO string) in the reader's own format. */
export const when = (iso: string) => new Date(iso).toLocaleString();
