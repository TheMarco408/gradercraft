// Kept apart from statistics-chart.ts so callers do not load the chart library.

/**
 * A score share (0–1) as one of three clear bands of the credit colors, for
 * the Modern style: red below half, amber from half, green from 80%.
 * Bands rather than a gradient: blends of red, amber and green turn olive.
 */
export function shareColor(share: number) {
  if (share >= 0.8) return 'var(--credit-full)';
  if (share >= 0.5) return 'var(--credit-partial)';
  return 'var(--credit-none)';
}
