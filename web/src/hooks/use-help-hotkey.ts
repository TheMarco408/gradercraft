import { normalizeHotkey, useHotkeys } from '@tanstack/react-hotkeys';
import { useMatchRoute, useNavigate } from '@tanstack/react-router';

/** `?` opens Help, except on the Grade page, where it shows the grading keys.
 * Registered as the `?` character, not `Shift+/`: the library matches
 * `Shift+/` by the physical Slash key, which is not `?` on many layouts. */
export function useHelpHotkey() {
  const navigate = useNavigate();
  const matchRoute = useMatchRoute();
  const grading = Boolean(
    matchRoute({ to: '/assignments/$assignmentId/grade' })
  );
  const onHelp = Boolean(matchRoute({ to: '/help' }));
  useHotkeys(
    grading || onHelp
      ? []
      : [
          {
            hotkey: normalizeHotkey('?'),
            options: { ignoreInputs: true },
            callback: (event) => {
              if (event.defaultPrevented || event.isComposing) return;
              event.preventDefault();
              void navigate({ to: '/help' });
            },
          },
        ],
    // The library prevents the default before the callback by default, so the
    // callback's own check above saw every press as already handled and Help
    // never opened. As in `useGradingHotkeys`.
    { preventDefault: false, stopPropagation: false }
  );
}
