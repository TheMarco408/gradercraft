export const minimumPassphrase = 8;

/** What is wrong with a new passphrase and its repeat, or undefined. */
export function passphraseProblem(first: string, second: string) {
  if (first.length < minimumPassphrase)
    return `Use at least ${minimumPassphrase} characters.`;
  if (first !== second) return 'The two passphrases are different.';
}
