import { usePreferences } from '@/stores/preferences';

const darkScheme = window.matchMedia('(prefers-color-scheme: dark)');

function systemTheme() {
  return darkScheme.matches ? 'dark' : 'light';
}

function disableTransitionsTemporarily() {
  const style = document.createElement('style');
  style.appendChild(
    document.createTextNode(
      '*,*::before,*::after{-webkit-transition:none!important;transition:none!important}'
    )
  );
  document.head.appendChild(style);

  return () => {
    window.getComputedStyle(document.body);
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        style.remove();
      });
    });
  };
}

function applyTheme() {
  const { theme } = usePreferences.getState();
  const restoreTransitions = disableTransitionsTemporarily();
  const root = document.documentElement;
  root.classList.remove('light', 'dark');
  root.classList.add(theme === 'system' ? systemTheme() : theme);
  applyAppearance();
  restoreTransitions();
}

/** Accent, high contrast and style, as `data-` attributes the stylesheet reads. */
export function applyAppearance() {
  const { accent, highContrast, interfaceStyle } = usePreferences.getState();
  const root = document.documentElement;
  if (accent === 'green') delete root.dataset.accent;
  else root.dataset.accent = accent;
  if (highContrast) root.dataset.contrast = 'high';
  else delete root.dataset.contrast;
  if (interfaceStyle === 'modern') root.dataset.style = 'modern';
  else delete root.dataset.style;
}

function followSystemTheme() {
  if (usePreferences.getState().theme === 'system') applyTheme();
}

export function syncTheme() {
  applyTheme();
  const unsubscribe = usePreferences.subscribe((state, previous) => {
    if (state.theme !== previous.theme) applyTheme();
    else if (
      state.accent !== previous.accent ||
      state.highContrast !== previous.highContrast ||
      state.interfaceStyle !== previous.interfaceStyle
    )
      applyAppearance();
  });
  darkScheme.addEventListener('change', followSystemTheme);
  return () => {
    unsubscribe();
    darkScheme.removeEventListener('change', followSystemTheme);
  };
}
