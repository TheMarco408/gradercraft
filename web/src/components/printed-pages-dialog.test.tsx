// @vitest-environment happy-dom
/** Checks which printed pages can be seen, and that Page setup offers them
 * only then. */
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { PageSetup, type PageSetupValues } from './page-setup';
import { printableVersions } from './printed-pages-dialog';

it('leaves out versions printed from an uploaded PDF', () => {
  expect(printableVersions([], [])).toEqual([]);
  expect(printableVersions([], [''])).toBeNull();
  expect(printableVersions(['A', 'B'], [])).toEqual(['A', 'B']);
  expect(printableVersions(['A', 'B'], ['A'])).toEqual(['B']);
  expect(printableVersions(['A', 'B'], ['A', 'B'])).toBeNull();
});

const values: PageSetupValues = {
  date: '',
  time_limit: '',
  show_date: true,
  show_time_limit: true,
  name_position: 'center',
  cover_page: false,
  heading: '',
  subtitle: '',
  page_numbers: 'number',
  footer: '',
  heading_image: { src: '', alt: '', width: 40, draw: false },
  instructions_image: {
    src: '',
    alt: '',
    width: 40,
    place: 'below',
  },
  blank_pages: 0,
  formula_sheet: '',
};

it('offers the printed pages while Page setup is closed', () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  const root = createRoot(container);
  const show = (onSeePages?: () => void) =>
    act(() =>
      root.render(
        <PageSetup
          values={values}
          disabled={false}
          open={false}
          onOpenChange={() => undefined}
          sheetName=""
          onSheetName={() => undefined}
          onChange={() => undefined}
          onSeePages={onSeePages}
        />
      )
    );
  const button = () =>
    [...container.querySelectorAll('button')].find((item) =>
      item.textContent?.includes('See printed pages')
    );
  const see = vi.fn();
  show(see);
  act(() => button()!.click());
  expect(see).toHaveBeenCalledOnce();
  show();
  expect(button()).toBeUndefined();
  act(() => root.unmount());
});
