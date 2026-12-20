import { Monitor, Moon, Sparkles, Square, Sun } from 'lucide-react';

import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
  setPreference,
  usePreferences,
  type Accent,
  type InterfaceStyle,
} from '@/stores/preferences';

const themes = [
  { value: 'light', label: 'Light', icon: Sun },
  { value: 'dark', label: 'Dark', icon: Moon },
  { value: 'system', label: 'System', icon: Monitor },
] as const;

// Classic stays the default; Modern lists what it costs (Help: Interface style).
const styleChoices = [
  {
    value: 'classic',
    label: 'Classic',
    icon: Square,
    detail: 'Plain and still. Lightest on older computers.',
  },
  {
    value: 'modern',
    label: 'Modern',
    icon: Sparkles,
    detail:
      'Colors by credit (also in the question editor), rounded cards and short animations. A little more drawing work, so it can feel slower on an older computer.',
  },
] as const satisfies readonly {
  value: InterfaceStyle;
  label: string;
  icon: unknown;
  detail: string;
}[];

// Each swatch is the accent's own light-mode color (index.css).
const accentChoices: { value: Accent; label: string; swatch: string }[] = [
  { value: 'green', label: 'Green', swatch: 'oklch(0.5 0.13 152)' },
  { value: 'blue', label: 'Blue', swatch: 'oklch(0.5 0.16 256)' },
  { value: 'purple', label: 'Purple', swatch: 'oklch(0.5 0.18 300)' },
  { value: 'gray', label: 'Gray', swatch: 'oklch(0.3 0.004 75)' },
];

export function ModeToggle({
  side = 'bottom',
  align = 'end',
  className,
}: {
  side?: 'top' | 'right' | 'bottom' | 'left';
  align?: 'start' | 'center' | 'end';
  className?: string;
}) {
  const theme = usePreferences((state) => state.theme);
  const accent = usePreferences((state) => state.accent);
  const highContrast = usePreferences((state) => state.highContrast);
  const interfaceStyle = usePreferences((state) => state.interfaceStyle);
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={<Button variant="ghost" size="icon" className={className} />}
        title="Appearance"
      >
        <Sun className="h-[1.2rem] w-[1.2rem] scale-100 rotate-0 transition-all dark:scale-0 dark:-rotate-90" />
        <Moon className="absolute h-[1.2rem] w-[1.2rem] scale-0 rotate-90 transition-all dark:scale-100 dark:rotate-0" />
        <span className="sr-only">Appearance</span>
      </DropdownMenuTrigger>
      <DropdownMenuContent side={side} align={align} className="w-64">
        <DropdownMenuGroup>
          <DropdownMenuLabel>Style</DropdownMenuLabel>
          <DropdownMenuRadioGroup
            value={interfaceStyle}
            onValueChange={(value) =>
              setPreference('interfaceStyle', value as InterfaceStyle)
            }
          >
            {styleChoices.map(({ value, label, icon: Icon, detail }) => (
              <DropdownMenuRadioItem
                key={value}
                value={value}
                className="min-h-9 items-start py-2 text-sm"
              >
                <Icon aria-hidden="true" className="mt-0.5" />
                <span className="grid gap-0.5">
                  <span>{label}</span>
                  <span className="text-xs whitespace-normal text-muted-foreground">
                    {detail}
                  </span>
                </span>
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuLabel>Theme</DropdownMenuLabel>
          <DropdownMenuRadioGroup
            value={theme}
            onValueChange={(value) =>
              setPreference('theme', value as (typeof themes)[number]['value'])
            }
          >
            {themes.map(({ value, label, icon: Icon }) => (
              <DropdownMenuRadioItem
                key={value}
                value={value}
                className="min-h-9 text-sm"
              >
                <Icon aria-hidden="true" />
                {label}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuLabel>Accent</DropdownMenuLabel>
          <DropdownMenuRadioGroup
            value={accent}
            onValueChange={(value) => setPreference('accent', value as Accent)}
          >
            {accentChoices.map(({ value, label, swatch }) => (
              <DropdownMenuRadioItem
                key={value}
                value={value}
                className="min-h-9 text-sm"
              >
                <span
                  aria-hidden="true"
                  className="size-4 rounded-full border border-border"
                  style={{ background: swatch }}
                />
                {label}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuCheckboxItem
          checked={highContrast}
          onCheckedChange={(checked) => setPreference('highContrast', checked)}
          className="min-h-9 text-sm"
        >
          High contrast
        </DropdownMenuCheckboxItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
