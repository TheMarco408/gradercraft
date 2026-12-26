/**
 * The rubric of one question: Correct, Partially Correct, Incorrect and
 * Bonus, with their points and feedback. Partially Correct and Bonus can be
 * split into criteria, and those of Partially Correct can be put in named
 * groups.
 */
import { useId, useState, type ReactNode } from 'react';
import { DragDropProvider } from '@dnd-kit/react';
import {
  Accessibility,
  type DragStartEvent,
  type DragEndEvent,
} from '@dnd-kit/dom';
import { isSortable, useSortable } from '@dnd-kit/react/sortable';
import { FolderInput, GripVertical, Plus, X } from 'lucide-react';
import type { QuestionEdit } from '@/api/queries';
import { itemCredit, worth } from '@/lib/answer-key-rows';
import { changeCriteria as mapCriteria, criteriaOf } from '@/lib/rubric-points';
import { Button } from './ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from './ui/dropdown-menu';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Textarea } from './ui/textarea';

type RubricItem = QuestionEdit['rubric'][number];
type DraftItem = Omit<RubricItem, 'subitems'> & {
  id: string;
  subitems: DraftItem[];
};
type Bounds = { min: number; max?: number };

/** A place a criterion can be moved to: a group, or none (`null`). */
type Target = { id: string | null; name: string };

/** Offered while naming a group; any name can be typed. */
const GROUP_NAMES = ['Syntax', 'Logic', 'Style', 'Output'];

/** A new criterion, or a new group holding `criteria`. */
const newGroup = (criteria: DraftItem[]): DraftItem => ({
  ...draftItem({ label: '', group: true, points_delta: null }),
  subitems: criteria,
});

/** What a group without a name of its own is called, and saved as. */
const groupName = (group: DraftItem, index: number) =>
  group.label.trim() || `Group ${index + 1}`;

const criterionAccessibility = Accessibility.configure({
  announcements: {
    dragstart: ({ operation: { source } }: DragStartEvent) =>
      source
        ? `Picked up ${source.handle?.getAttribute('aria-label')?.replace(/^Move /, '') ?? 'criterion'}. Use arrow keys to reorder, then Space to drop.`
        : undefined,
    dragover: () => undefined,
    dragend: ({ canceled }: DragEndEvent) =>
      canceled ? 'Move canceled.' : 'Move completed.',
  },
});

function draftItem(item: RubricItem): DraftItem {
  return {
    ...item,
    id: crypto.randomUUID(),
    subitems: (item.subitems ?? []).map(draftItem),
  };
}

function syncItems(rubric: RubricItem[], current: DraftItem[]): DraftItem[] {
  return rubric.map((item, index) => ({
    ...item,
    id: current[index]?.id ?? crypto.randomUUID(),
    subitems: syncItems(item.subitems ?? [], current[index]?.subitems ?? []),
  }));
}

function rubricValue({ id: _id, subitems, ...item }: DraftItem): RubricItem {
  return { ...item, subitems: subitems.map(rubricValue) };
}

function defaultRubric(points: number): DraftItem[] {
  return [
    { label: 'Correct', points_delta: 0 },
    { label: 'Partially Correct', points_delta: -points / 2 },
    { label: 'Incorrect', points_delta: -points },
  ].map(draftItem);
}

const round = (value: number) => Math.round(value * 100) / 100;
const total = (items: DraftItem[]) =>
  round(items.reduce((sum, item) => sum + worth(item), 0));
const signed = (value: number) => `${value > 0 ? '+' : ''}${value}`;

function PointsInput({
  label,
  value,
  bounds,
  bonus,
  disabled,
  onChange,
}: {
  label: string;
  value: number | null | undefined;
  bounds: Bounds;
  bonus: boolean;
  disabled: boolean;
  onChange: (value: number | null) => void;
}) {
  const [error, setError] = useState('');
  const errorId = useId();
  return (
    <div className="flex shrink-0 flex-col items-end gap-1">
      <Label className="flex items-center gap-1.5 text-sm leading-normal">
        <span className="sr-only">{label} points</span>
        <Input
          className="w-20 text-end tabular-nums"
          type="number"
          step="any"
          min={bounds.min}
          max={bounds.max}
          aria-invalid={!!error}
          aria-describedby={error ? errorId : undefined}
          value={value ?? ''}
          disabled={disabled}
          onChange={(event) => {
            const next = event.target.valueAsNumber;
            if (
              event.target.value &&
              (!Number.isFinite(next) ||
                next < bounds.min ||
                (bounds.max !== undefined && next > bounds.max))
            ) {
              setError(
                bonus
                  ? 'Bonus points must be zero or greater.'
                  : `Use a value from ${bounds.min} to ${bounds.max}.`
              );
              return;
            }
            setError('');
            onChange(Number.isFinite(next) ? next : null);
          }}
          onBlur={() => setError('')}
        />
        <span aria-hidden="true" className="text-muted-foreground">
          pts
        </span>
      </Label>
      {error && (
        <p id={errorId} role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}

function FeedbackInput({
  label,
  value,
  disabled,
  onChange,
}: {
  label: string;
  value: string | null | undefined;
  disabled: boolean;
  onChange: (value: string | null) => void;
}) {
  return (
    <Label className="block text-sm leading-normal">
      <span className="sr-only">Feedback for {label}</span>
      <Textarea
        value={value ?? ''}
        disabled={disabled}
        placeholder="Feedback shown with this score (optional)"
        className="min-h-8"
        onChange={(event) => onChange(event.target.value || null)}
      />
    </Label>
  );
}

function Criterion({
  item,
  index,
  count,
  group,
  bounds,
  bonus,
  disabled,
  targets,
  onMove,
  onChange,
  onRemove,
}: {
  item: DraftItem;
  index: number;
  count: number;
  /** Which list it is sorted in. */
  group: string;
  /** The other places it can go; empty when the rubric has no groups. */
  targets: Target[];
  onMove: (targetId: string | null) => void;
  bounds: Bounds;
  bonus: boolean;
  disabled: boolean;
  onChange: (item: DraftItem) => void;
  onRemove: () => void;
}) {
  const { ref, handleRef, isDragging, isDropTarget } = useSortable({
    id: item.id,
    index,
    group,
    type: group,
    accept: group,
    disabled: disabled || count < 2,
  });
  // What a blank criterion is called, and saved as (`_render_rubric`).
  const name = item.label.trim() || `Criterion ${index + 1}`;
  return (
    <li
      ref={ref}
      data-rubric-index={index}
      className={`space-y-2 bg-background py-2 ${isDragging ? 'opacity-60' : ''} ${isDropTarget ? 'ring-2 ring-ring' : ''}`}
    >
      <div className="grid grid-cols-[2rem_minmax(0,1fr)_auto_auto] items-start gap-2">
        <Button
          ref={handleRef}
          type="button"
          variant="ghost"
          size="icon"
          disabled={disabled || count < 2}
          className="shrink-0 cursor-grab touch-none active:cursor-grabbing"
          aria-label={`Move ${name}`}
        >
          <GripVertical aria-hidden="true" />
        </Button>
        <Label className="col-span-3 block min-w-0 text-sm leading-normal @min-[28rem]:col-span-1">
          <span className="sr-only">Criterion {index + 1}</span>
          <Input
            value={item.label}
            disabled={disabled}
            // Left blank, it is saved under this name.
            placeholder={name}
            onChange={(event) =>
              onChange({ ...item, label: event.target.value })
            }
          />
        </Label>
        <div className="col-start-2 justify-self-start @min-[28rem]:col-start-auto">
          <PointsInput
            label={name}
            value={item.points_delta}
            bounds={bounds}
            bonus={bonus}
            disabled={disabled}
            onChange={(points_delta) => onChange({ ...item, points_delta })}
          />
        </div>
        <div className="col-start-4 flex">
          {targets.length > 0 && (
            <DropdownMenu>
              <DropdownMenuTrigger
                disabled={disabled}
                aria-label={`Move ${name} to a group`}
                title="Move to a group"
                render={<Button type="button" variant="ghost" size="icon" />}
              >
                <FolderInput aria-hidden="true" />
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-48">
                {targets.map((target) => (
                  <DropdownMenuItem
                    key={target.id ?? ''}
                    onClick={() => onMove(target.id)}
                  >
                    {target.id === null
                      ? target.name
                      : `Move to ${target.name}`}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          )}
          <Button
            type="button"
            variant="ghost"
            size="icon"
            data-tone="red"
            disabled={disabled}
            aria-label={`Remove ${name}`}
            title="Remove criterion"
            onClick={onRemove}
          >
            <X aria-hidden="true" />
          </Button>
        </div>
      </div>
      <div className="ps-10">
        <FeedbackInput
          label={name}
          value={item.default_comment}
          disabled={disabled}
          onChange={(default_comment) => onChange({ ...item, default_comment })}
        />
      </div>
    </li>
  );
}

/** A named group of criteria, sorted among its neighbours like a criterion. */
function CriterionGroup({
  item,
  index,
  count,
  group,
  disabled,
  onChange,
  onRemove,
  onAdd,
  children,
}: {
  item: DraftItem;
  index: number;
  count: number;
  group: string;
  disabled: boolean;
  onChange: (item: DraftItem) => void;
  /** Takes the group away and keeps its criteria. */
  onRemove: () => void;
  onAdd: () => void;
  /** The list of its criteria. */
  children: ReactNode;
}) {
  const { ref, handleRef, isDragging, isDropTarget } = useSortable({
    id: item.id,
    index,
    group,
    type: group,
    accept: group,
    disabled: disabled || count < 2,
  });
  const name = groupName(item, index);
  const namesId = useId();
  return (
    <li
      ref={ref}
      data-rubric-index={index}
      className={`py-2 ${isDragging ? 'opacity-60' : ''} ${isDropTarget ? 'ring-2 ring-ring' : ''}`}
    >
      <div
        role="group"
        aria-label={`Group ${name}`}
        className="space-y-1 border bg-background p-2"
      >
        <div className="flex flex-wrap items-center gap-2">
          <Button
            ref={handleRef}
            type="button"
            variant="ghost"
            size="icon"
            disabled={disabled || count < 2}
            className="shrink-0 cursor-grab touch-none active:cursor-grabbing"
            aria-label={`Move group ${name}`}
          >
            <GripVertical aria-hidden="true" />
          </Button>
          <Input
            value={item.label}
            disabled={disabled}
            list={namesId}
            aria-label={`Name of group ${index + 1}`}
            placeholder={`${name} (such as Syntax or Logic)`}
            className="min-w-40 flex-1 font-medium"
            onChange={(event) =>
              onChange({ ...item, label: event.target.value })
            }
          />
          <datalist id={namesId}>
            {GROUP_NAMES.map((suggestion) => (
              <option key={suggestion} value={suggestion} />
            ))}
          </datalist>
          <div
            role="group"
            aria-label={`How many criteria of ${name} can be chosen`}
            className="flex border border-border"
          >
            {[
              { one: false, label: 'Choose any' },
              { one: true, label: 'Choose one' },
            ].map((option) => (
              <Button
                key={option.label}
                type="button"
                size="sm"
                variant={option.one === !!item.pick_one ? 'secondary' : 'ghost'}
                aria-pressed={option.one === !!item.pick_one}
                disabled={disabled}
                onClick={() => {
                  const { pick_one: _, ...rest } = item;
                  onChange(option.one ? { ...rest, pick_one: true } : rest);
                }}
              >
                {option.label}
              </Button>
            ))}
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            data-tone="red"
            disabled={disabled}
            aria-label={`Remove group ${name}`}
            title="Remove the group and keep its criteria"
            onClick={onRemove}
          >
            <X aria-hidden="true" />
          </Button>
        </div>
        <div className="ps-4">
          {children}
          {!item.subitems.length && (
            <p className="py-1 text-sm text-destructive">
              Add a criterion or remove this group.
            </p>
          )}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            data-tone="green"
            disabled={disabled}
            aria-label={`Add criterion to ${name}`}
            onClick={onAdd}
          >
            <Plus aria-hidden="true" />
            Add criterion
          </Button>
        </div>
      </div>
    </li>
  );
}

function CriteriaList({
  items,
  bounds,
  bonus,
  disabled,
  groupId = null,
  targets,
  onMove,
  onRemoveGroup,
  onRemove,
  onChange,
}: {
  items: DraftItem[];
  /** The group whose criteria these are; null for the item's own list. */
  groupId?: string | null;
  /** Every place a criterion can be in; empty without groups. */
  targets: Target[];
  onMove: (criterion: DraftItem, targetId: string | null) => void;
  onRemoveGroup?: (group: DraftItem) => void;
  onRemove: (criterion: DraftItem) => void;
  bounds: Bounds;
  bonus: boolean;
  disabled: boolean;
  onChange: (items: DraftItem[]) => void;
}) {
  const group = useId();
  const [announcement, setAnnouncement] = useState('');
  return (
    <DragDropProvider
      plugins={(defaults) =>
        defaults.map((plugin) =>
          plugin === Accessibility ? criterionAccessibility : plugin
        )
      }
      onDragEnd={(event) => {
        const source = event.operation.source;
        if (
          !disabled &&
          !event.canceled &&
          isSortable(source) &&
          source.initialIndex !== source.index
        ) {
          const next = [...items];
          const [item] = next.splice(source.initialIndex, 1);
          next.splice(source.index, 0, item);
          onChange(next);
          setAnnouncement(
            `Moved ${item.label} to position ${source.index + 1} of ${items.length}.`
          );
        }
        const handle = source?.handle;
        if (handle instanceof HTMLElement)
          requestAnimationFrame(() => handle.focus());
      }}
    >
      <ul data-rubric-list className="@container divide-y border-s ps-2">
        {items.map((item, index) => {
          const change = (updated: DraftItem) =>
            onChange(
              items.map((value) => (value.id === item.id ? updated : value))
            );
          if (item.group)
            return (
              <CriterionGroup
                key={item.id}
                item={item}
                index={index}
                count={items.length}
                group={group}
                disabled={disabled}
                onChange={change}
                onRemove={() => onRemoveGroup?.(item)}
                onAdd={() =>
                  change({
                    ...item,
                    subitems: [
                      ...item.subitems,
                      draftItem({ label: '', points_delta: 0 }),
                    ],
                  })
                }
              >
                <CriteriaList
                  items={item.subitems}
                  bounds={bounds}
                  bonus={bonus}
                  disabled={disabled}
                  groupId={item.id}
                  targets={targets}
                  onMove={onMove}
                  onRemove={(criterion) =>
                    change({
                      ...item,
                      subitems: item.subitems.filter(
                        (value) => value.id !== criterion.id
                      ),
                    })
                  }
                  onChange={(subitems) => change({ ...item, subitems })}
                />
              </CriterionGroup>
            );
          return (
            <Criterion
              key={item.id}
              item={item}
              index={index}
              count={items.length}
              group={group}
              bounds={bounds}
              bonus={bonus}
              disabled={disabled}
              targets={targets.filter((target) => target.id !== groupId)}
              onMove={(targetId) => onMove(item, targetId)}
              onChange={change}
              onRemove={() => onRemove(item)}
            />
          );
        })}
      </ul>
      <span role="status" className="sr-only">
        {announcement}
      </span>
    </DragDropProvider>
  );
}

function RubricLevel({
  item,
  index,
  rubric,
  points,
  positive,
  disabled,
  onChange,
  onRemove,
}: {
  item: DraftItem;
  index: number;
  rubric: DraftItem[];
  points: number;
  positive: boolean;
  disabled: boolean;
  onChange: (item: DraftItem) => void;
  onRemove?: () => void;
}) {
  const bonus = item.label === 'Bonus';
  const fixed = item.label === 'Correct' || item.label === 'Incorrect';
  const bounds: Bounds = bonus
    ? { min: 0 }
    : positive
      ? { min: 0, max: points }
      : { min: -points, max: 0 };
  const criteria = item.subitems;
  const criteriaTotal = total(criteria);
  const canSplit = bonus || item.label === 'Partially Correct';
  // Only Partially Correct has groups.
  const canGroup = item.label === 'Partially Correct';
  const [announcement, setAnnouncement] = useState('');
  const groups = criteria.filter((entry) => entry.group);
  const targets: Target[] = groups.length
    ? [
        ...criteria.flatMap((entry, at) =>
          entry.group ? [{ id: entry.id, name: groupName(entry, at) }] : []
        ),
        { id: null, name: 'Take out of the group' },
      ]
    : [];

  function apply(subitems: DraftItem[]) {
    onChange({
      ...item,
      // An item with criteria has no value of its own.
      points_delta: subitems.length ? null : criteriaTotal,
      subitems,
    });
  }

  /** Make the item one value again, with that of its only criterion. */
  function collapse(only: DraftItem) {
    onChange({
      ...item,
      points_delta: only.points_delta ?? 0,
      default_comment: item.default_comment || only.default_comment,
      subitems: [],
    });
  }

  function removeCriterion(criterion: DraftItem) {
    const rest = criteria.filter((value) => value.id !== criterion.id);
    // Removing down to one criterion is a plain item again: add a criterion
    // and remove it, and the rubric is as it was. A group left alone stays.
    if (rest.length === 1 && !rest[0].group) collapse(rest[0]);
    else apply(rest);
  }

  /** The group goes; its criteria stay, where the group was. */
  function removeGroup(group: DraftItem) {
    const rest = criteria.flatMap((entry) =>
      entry.id === group.id ? group.subitems : [entry]
    );
    // Adding a group to a plain item and removing it leaves it plain.
    if (rest.length === 1 && !rest[0].group && !rest[0].label.trim())
      collapse(rest[0]);
    else apply(rest);
    setAnnouncement(
      group.subitems.length
        ? 'Group removed. Its criteria are kept.'
        : 'Group removed.'
    );
  }

  /** Whether anything was entered for a criterion. */
  const used = (entry: DraftItem) =>
    !!(entry.label.trim() || entry.points_delta || entry.default_comment);

  function moveCriterion(criterion: DraftItem, targetId: string | null) {
    const without = criteria
      .filter((entry) => entry.id !== criterion.id)
      .map((entry) =>
        entry.group
          ? {
              ...entry,
              subitems: entry.subitems.filter(
                (value) => value.id !== criterion.id
              ),
            }
          : entry
      );
    apply(
      targetId === null
        ? [...without, criterion]
        : without.map((entry) =>
            entry.id === targetId
              ? {
                  ...entry,
                  // A new group's untouched first criterion makes way.
                  subitems: [...entry.subitems.filter(used), criterion],
                }
              : entry
          )
    );
    setAnnouncement('Criterion moved.');
  }

  /** A new criterion that takes over the item's value and feedback, so
   * splitting an item changes no grade and hides no text. */
  const firstCriterion = () =>
    draftItem({
      label: '',
      points_delta: item.points_delta ?? 0,
      default_comment: item.default_comment,
    });
  const blankCriterion = () => draftItem({ label: '', points_delta: 0 });

  function addCriterion() {
    if (criteria.length) apply([...criteria, blankCriterion()]);
    else
      onChange({
        ...item,
        points_delta: null,
        default_comment: null,
        subitems: [firstCriterion(), blankCriterion()],
      });
  }

  function addGroup() {
    if (criteria.length) apply([...criteria, newGroup([blankCriterion()])]);
    else
      onChange({
        ...item,
        points_delta: null,
        default_comment: null,
        subitems: [newGroup([firstCriterion()])],
      });
  }

  /** Feedback typed on a split item before: graders see only its criteria's. */
  function moveFeedback() {
    let moved = false;
    const give = (entry: DraftItem): DraftItem => {
      if (moved) return entry;
      if (entry.group) return { ...entry, subitems: entry.subitems.map(give) };
      moved = true;
      return {
        ...entry,
        default_comment: [entry.default_comment, item.default_comment]
          .filter(Boolean)
          .join('\n'),
      };
    };
    const subitems = criteria.map(give);
    if (moved) onChange({ ...item, default_comment: null, subitems });
  }
  return (
    <li
      data-rubric-index={index}
      data-credit={itemCredit(rubric, points, item)}
      className="rubric-level space-y-2 p-3"
    >
      <div className="flex min-h-8 flex-wrap items-center gap-2">
        <h5 className="min-w-0 flex-1 font-medium">{item.label}</h5>
        {criteria.length ? (
          <span className="text-muted-foreground tabular-nums">
            {signed(criteriaTotal)} pts total
          </span>
        ) : fixed ? (
          <span
            className="text-muted-foreground tabular-nums"
            title="Set by the question's points and scoring method"
          >
            {signed(item.points_delta ?? 0)} pts
          </span>
        ) : (
          <PointsInput
            label={item.label}
            value={item.points_delta}
            bounds={bounds}
            bonus={bonus}
            disabled={disabled}
            onChange={(points_delta) => onChange({ ...item, points_delta })}
          />
        )}
        {onRemove && (
          <Button
            type="button"
            variant="ghost"
            size="icon"
            data-tone="red"
            disabled={disabled}
            aria-label={`Remove ${item.label}`}
            title={`Remove ${item.label.toLowerCase()}`}
            onClick={onRemove}
          >
            <X aria-hidden="true" />
          </Button>
        )}
      </div>
      {!criteria.length ? (
        <FeedbackInput
          label={item.label}
          value={item.default_comment}
          disabled={disabled}
          onChange={(default_comment) => onChange({ ...item, default_comment })}
        />
      ) : (
        item.default_comment != null &&
        item.default_comment !== '' && (
          <div className="space-y-2 border border-dashed p-2">
            <p className="text-sm">
              Graders don&rsquo;t see feedback written on {item.label} itself.
              Move it to a criterion, or remove it.
            </p>
            <FeedbackInput
              label={item.label}
              value={item.default_comment}
              disabled={disabled}
              onChange={(default_comment) =>
                onChange({ ...item, default_comment })
              }
            />
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={disabled}
                onClick={moveFeedback}
              >
                Move to the first criterion
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={disabled}
                data-tone="red"
                onClick={() => onChange({ ...item, default_comment: null })}
              >
                Remove it
              </Button>
            </div>
          </div>
        )
      )}
      {!!item.notes?.length && (
        <p className="text-sm whitespace-pre-wrap text-muted-foreground">
          {item.notes.join('\n')}
        </p>
      )}
      {!!criteria.length && (
        <CriteriaList
          items={criteria}
          bounds={bounds}
          bonus={bonus}
          disabled={disabled}
          targets={targets}
          onMove={moveCriterion}
          onRemove={removeCriterion}
          onRemoveGroup={removeGroup}
          onChange={apply}
        />
      )}
      {!bonus && !!criteria.length && Math.abs(criteriaTotal) > points && (
        <p className="text-sm text-muted-foreground">
          {positive
            ? `Together these can award ${criteriaTotal} pts; scores stop at ${points}.`
            : `Together these can take off ${-criteriaTotal} pts; scores stop at 0.`}
        </p>
      )}
      {canSplit && (
        <div className="flex flex-wrap gap-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            data-tone="green"
            disabled={disabled}
            onClick={addCriterion}
          >
            <Plus aria-hidden="true" />
            {criteria.length ? 'Add criterion' : 'Split into criteria'}
          </Button>
          {canGroup && (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              data-tone="green"
              disabled={disabled}
              onClick={addGroup}
            >
              <Plus aria-hidden="true" />
              Add group
            </Button>
          )}
        </div>
      )}
      <span role="status" className="sr-only">
        {announcement}
      </span>
    </li>
  );
}

export function RubricEditor({
  rubric,
  points,
  disabled,
  onChange,
}: {
  rubric: RubricItem[];
  points: number;
  disabled: boolean;
  onChange: (rubric: RubricItem[]) => void;
}) {
  const [items, setItems] = useState(() => rubric.map(draftItem));
  const [receivedRubric, setReceivedRubric] = useState(rubric);
  const headingId = useId();
  if (rubric !== receivedRubric) {
    setReceivedRubric(rubric);
    // Retain drag identities and input focus when the question rescales points.
    setItems(syncItems(rubric, items));
  }
  function update(next: DraftItem[]) {
    setItems(next);
    onChange(next.map(rubricValue));
  }
  const values = items
    .filter((item) => item.label !== 'Bonus')
    .flatMap((item) => criteriaOf([item]))
    .map((item) => item.points_delta ?? 0);
  const positive =
    !values.some((value) => value < 0) && values.some((value) => value > 0);

  function setScoring(award: boolean) {
    if (award === positive) return;
    update(
      items.map((item) => {
        if (item.label === 'Bonus') return item;
        if (item.label === 'Correct')
          return { ...item, points_delta: award ? points : 0 };
        if (item.label === 'Incorrect')
          return { ...item, points_delta: award ? 0 : -points };
        if (item.subitems.length)
          return {
            ...item,
            points_delta: null,
            subitems: mapCriteria(item.subitems, (child) => ({
              ...child,
              points_delta: -(child.points_delta ?? 0),
            })),
          };
        return {
          ...item,
          points_delta: (item.points_delta ?? 0) + (award ? points : -points),
        };
      })
    );
  }

  if (!items.length)
    return (
      <section
        aria-labelledby={headingId}
        className="flex flex-wrap items-center gap-x-4 gap-y-2"
      >
        <div className="min-w-0 flex-1">
          <h4
            id={headingId}
            data-kind="rubric"
            className="gc-section-title font-medium"
          >
            Rubric
          </h4>
          <p className="text-sm text-muted-foreground">
            Optional. Gives graders preset scores and feedback.
          </p>
        </div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          data-tone="green"
          disabled={disabled}
          onClick={() => update(defaultRubric(points))}
        >
          <Plus aria-hidden="true" />
          Add rubric
        </Button>
      </section>
    );

  return (
    <section aria-labelledby={headingId} className="space-y-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <h4
          id={headingId}
          data-kind="rubric"
          className="gc-section-title font-medium"
        >
          Rubric
        </h4>
        <div
          role="group"
          aria-label="Scoring method"
          className="flex border border-border"
        >
          {[
            { award: false, label: `Deduct from ${points}` },
            { award: true, label: 'Award from 0' },
          ].map((option) => (
            <Button
              key={option.label}
              type="button"
              size="sm"
              variant={option.award === positive ? 'secondary' : 'ghost'}
              aria-pressed={option.award === positive}
              disabled={disabled}
              onClick={() => setScoring(option.award)}
            >
              {option.label}
            </Button>
          ))}
        </div>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          className="ms-auto"
          data-tone="red"
          disabled={disabled}
          onClick={() => update([])}
        >
          Remove rubric
        </Button>
      </div>
      <p className="text-sm text-muted-foreground">
        Scores stay between 0 and {points}. Changing the question&rsquo;s points
        rescales these values; bonus points stay fixed and are added last.
      </p>
      <ul data-rubric-list className="divide-y border">
        {items.map((item, index) => (
          <RubricLevel
            key={item.id}
            item={item}
            index={index}
            rubric={items}
            points={points}
            positive={positive}
            disabled={disabled}
            onChange={(updated) =>
              update(
                items.map((value) => (value.id === item.id ? updated : value))
              )
            }
            onRemove={
              item.label === 'Bonus'
                ? () => update(items.filter((value) => value.id !== item.id))
                : undefined
            }
          />
        ))}
      </ul>
      {!items.some((item) => item.label === 'Bonus') && (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          data-tone="green"
          disabled={disabled}
          onClick={() =>
            update([
              ...items,
              draftItem({
                label: 'Bonus',
                subitems: [{ label: '', points_delta: 1 }],
              }),
            ])
          }
        >
          <Plus aria-hidden="true" />
          Add bonus
        </Button>
      )}
    </section>
  );
}
