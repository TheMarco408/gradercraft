/** Picks which version of an assignment to show; drawn only when there are several. */
import { useId } from 'react';
import { Label } from './ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from './ui/select';

export function VersionChoice({
  versions,
  value,
  onChange,
}: {
  versions: readonly string[];
  value: string;
  onChange: (version: string) => void;
}) {
  const id = useId();
  if (versions.length < 2) return null;
  return (
    <div className="flex items-center gap-2">
      <Label htmlFor={id} className="text-sm">
        Version
      </Label>
      <Select
        value={value}
        onValueChange={(next) => {
          if (next) onChange(next);
        }}
      >
        <SelectTrigger id={id} className="min-w-20">
          <SelectValue />
        </SelectTrigger>
        <SelectContent align="end" alignItemWithTrigger={false}>
          {versions.map((version) => (
            <SelectItem key={version} value={version}>
              {version}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}
