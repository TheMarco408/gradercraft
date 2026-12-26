/** The answer key format in short, with an example to copy for each part. */
import { useState, type ReactNode } from 'react';
import { Check, Copy } from 'lucide-react';
import assignment from '@/lib/qa-format/assignment.md?raw';
import extras from '@/lib/qa-format/extras.md?raw';
import question from '@/lib/qa-format/question.md?raw';
import multipleChoice from '@/lib/qa-format/multiple-choice.md?raw';
import namePage from '@/lib/qa-format/name-page.md?raw';
import parts from '@/lib/qa-format/parts.md?raw';
import rubric from '@/lib/qa-format/rubric.md?raw';
import versions from '@/lib/qa-format/versions.md?raw';
import media from '@/lib/qa-format/media.md?raw';
import space from '@/lib/qa-format/space.md?raw';
import { Button } from './ui/button';

function Code({ children }: { children: ReactNode }) {
  return (
    <code className="rounded-sm bg-muted px-1 py-0.5 font-mono text-xs">
      {children}
    </code>
  );
}

const sections: { title: string; description: ReactNode; example: string }[] = [
  {
    title: 'Assignment',
    description: (
      <>
        Start with the title between two <Code>---</Code> lines. Instructions
        are optional.
      </>
    ),
    example: assignment,
  },
  {
    title: 'Heading, date and extra pages',
    description: (
      <>
        All optional. <Code>heading</Code> prints above the title and{' '}
        <Code>subtitle</Code> below it. The date and time limit print unless{' '}
        <Code>show_date</Code> or <Code>show_time_limit</Code> says{' '}
        <Code>no</Code>. <Code>blank_pages</Code> adds extra answer pages after
        the questions. <Code>page_numbers</Code> (<Code>number</Code>,{' '}
        <Code>page</Code>, <Code>page_of</Code> or <Code>none</Code>) and{' '}
        <Code>footer</Code> set what prints at the bottom of each page.
      </>
    ),
    example: extras,
  },
  {
    title: 'Name and cover page',
    description: (
      <>
        <Code>name_position</Code> puts the Name and Student ID lines under the
        title (<Code>center</Code>, the default) or in the top <Code>left</Code>{' '}
        or <Code>right</Code> corner of page 1. <Code>cover_page: yes</Code>{' '}
        makes page 1 a cover, with the header centred and the questions on page
        2. The two can be combined.
      </>
    ),
    example: namePage,
  },
  {
    title: 'Question',
    description: (
      <>
        Each top-level bullet is a question. Put its points in parentheses
        (whole or half points, like <Code>(2.5 points)</Code>) and list every
        accepted answer under <Code>**Correct**</Code>.
      </>
    ),
    example: question,
  },
  {
    title: 'Multiple choice',
    description: (
      <>
        Label choices A, B, C in order under <Code>**Choices**</Code>. List each
        correct label under <Code>**Correct**</Code>, or leave it out until you
        have chosen: the question is not scored before that. Add{' '}
        <Code>**Type** select all</Code> to print “Select all that apply.”
      </>
    ),
    example: multipleChoice,
  },
  {
    title: 'Parts',
    description:
      'Indent questions under a question to split it into parts with their own points.',
    example: parts,
  },
  {
    title: 'Rubric',
    description: (
      <>
        Use exactly one Correct, Partially Correct, and Incorrect row. Award
        points from zero with <Code>+</Code> values, or deduct from full credit
        with <Code>-</Code> values. Don’t mix the two. Partially Correct can
        hold several criteria, alone or in groups named with{' '}
        <Code>**Group**</Code>; with <Code>(pick one)</Code> graders choose at
        most one of a group. Criteria need not add up to the points.
      </>
    ),
    example: rubric,
  },
  {
    title: 'Code and pictures',
    description: (
      <>
        Put code between <Code>```</Code> lines under <Code>**Code**</Code>; it
        prints exactly as written. List pictures under <Code>**Image**</Code>{' '}
        with a printed width: 35% small, 60% medium, 100% full, or any size from
        10% to 100%. Add <Code>draw</Code>, as in{' '}
        <Code>{'{width=60% draw}'}</Code>, for a picture students draw on, such
        as blank axes: it is cut out with the answer. Paste or drop a picture on
        a question to add it.
      </>
    ),
    example: media,
  },
  {
    title: 'Answer space',
    description: (
      <>
        Under <Code>**Space**</Code>, give a question or part its writing space
        in ruled lines, such as <Code>12 lines</Code>, or give a question the{' '}
        <Code>rest of page</Code>. Questions without it share what is left.{' '}
        <Code>**New page**</Code> starts a question at the top of a new page.
      </>
    ),
    example: space,
  },
  {
    title: 'Versions',
    description: (
      <>
        Put each version’s questions under its own <Code>##</Code> heading. The
        version prints after the title only when there are versions.
      </>
    ),
    example: versions,
  },
];

function CopyButton({ text, label }: { text: string; label: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <Button
      type="button"
      variant="ghost"
      size="sm"
      aria-label={copied ? `Copied ${label} example` : `Copy ${label} example`}
      onClick={() => {
        void navigator.clipboard.writeText(text).then(() => {
          setCopied(true);
          globalThis.setTimeout(() => setCopied(false), 1500);
        });
      }}
    >
      {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
      {copied ? 'Copied' : 'Copy'}
    </Button>
  );
}

export function QAFormatGuide() {
  return (
    <div className="space-y-8">
      {sections.map((section) => (
        <section key={section.title} className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <h3 className="font-medium">{section.title}</h3>
            <CopyButton text={section.example} label={section.title} />
          </div>
          <p className="text-muted-foreground">{section.description}</p>
          <pre className="overflow-x-auto rounded-md border bg-muted/50 p-3 font-mono text-xs leading-relaxed">
            {section.example.trimEnd()}
          </pre>
        </section>
      ))}
    </div>
  );
}
