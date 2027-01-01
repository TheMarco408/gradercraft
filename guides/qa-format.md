# Question Answer File Specification

This document outlines the structure and format for the question answer file (QA file). QA files are used to outline assignments to generate templates for.

## Structure

A QA file is a markdown that uses YAML frontmatter for metadata and bullets for question content.

---

## Frontmatter

Use standard `---` delimiters.

Supported fields:

- `title` - Assignment title
- `instructions` - Assignment instructions
- `continued_page_header` - Optional text for continued pages
- `questions_start_page` - `1` or `2`
- `date` - Optional date. The standard header prints it under the title; a header built in an assignment style prints it where it says `{date}`
- `time_limit` - Optional time limit (for example `50 minutes`), printed the same way or where a built header says `{time_limit}`
- `show_date`, `show_time_limit` - `no` keeps the date or time limit in the answer key but does not print it. Both are printed when these are left out
- `heading` - Optional text printed above the title, such as a school or course name
- `heading_image` - Optional picture printed above the title: `![School logo](assets/logo.png){width=30%}`
- `subtitle` - Optional text printed right below the title, such as a unit or chapter; it may have several lines
- `instructions_image` - Optional picture printed by the instructions: `![Setup](assets/setup.png){width=40% place=right}`. `place` is `below` (the default), `above`, `left` or `right`
- `blank_pages` - Optional number of extra answer pages after the questions, 0 to 20
- `page_numbers` - How the pages are numbered: `number` ("3", the default), `page` ("Page 3"), `page_of` ("Page 3 of 5") or `none`
- `footer` - Optional line of text at the bottom of every page, up to 120 characters; a long one is made smaller or cut short so it does not run into the page number. It may not contain `page` followed by a number, which would be read as the page's number in a scan
- `name_position` - Where the Name and Student ID lines go, in lower case: `center` (under the title, the default), `left` (top left corner of page 1) or `right` (top right corner of page 1)
- `cover_page` - `yes` makes page 1 a cover: the header is centred on the page and the questions start on page 2. `no` (the default) keeps the questions on page 1
- `formula_sheet` - Optional PDF printed at the very end: `assets/<name>.pdf`

> [!NOTE]
> All fields are optional except for `title`.

> [!TIP]
> Use `|` for multi-line text.

A `page_numbers` or `footer` in the answer key is used instead of what the
assignment style's footer says. The formula sheet is printed as it is, without
either.

`name_position` and `cover_page` can be combined. For example,
`name_position: left` with `cover_page: yes` puts the name in the top left
corner of a cover page, and the title is centred below it. Two kinds of style
header keep their own layout: a style made from your own PDF header decides
where the name goes, so `name_position` does not move it; a header built in a
style stays at the top of page 1, even on a cover page.

```md
---
title: Quiz 2
subtitle: Chapters 5 to 9
name_position: left
cover_page: yes
instructions: Show all your work.
---
```

```md
---
title: Midterm 1
heading: |
  Lincoln High School
  Computer Science Department
heading_image: ![School logo](assets/logo.png){width=30%}
subtitle: Chapters 1 to 4
instructions: Show your work.
instructions_image: ![Setup](assets/setup.png){width=40% place=right}
date: March 3
time_limit: 50 minutes
show_time_limit: no
blank_pages: 2
page_numbers: page_of
footer: Good luck!
formula_sheet: assets/formulas.pdf
---
```

Each extra answer page prints a large `EXTRA PAGE 1 of 2` and a pattern of its
own, so GraderCraft recognizes it in a scan and does not look for questions on
it. Extra pages and the formula sheet count as pages of the assignment. When
students keep the formula sheet, set **Pages each student hands in** to the
number they give back.

---

## Version Sections

To define multiple versions, group each version under an `##` header:

- `## Version A`
- `## Version B`

The `Version` prefix is optional in parsing, but recommended for readability.

Without versions, leave the `##` header out. The version is printed after the
title, as in `Quiz 1 (A)`, only when the assignment has versions.

---

## Question Format (Indentation-Based)

Each top-level bullet (`- ...`) is a question.

Use inline points in the question text:

- `(10 points) What is ...?`

The text after the points is optional, so `- (10 points)` is a complete
question. The web app's outline shows this text as the question title.

### Subquestions

Subquestions are nested bullets directly under a question (and are treated as question parts).

### Correct Answers

Use a `**Correct**` section under a question or subquestion. Multiple correct answers are supported.

- `- **Correct**`
  - `- answer 1`
  - `- answer 2`

### Multiple Choice

Use a `**Choices**` section under a question or subquestion to define a multiple-choice question.

- `- **Choices**`
  - `- A) option text`
  - `- B) option text`

Rules:

- `**Choices**` implies the question is multiple choice.
- Choices must use contiguous labels starting at `A`.
- Supported choice formats are `A) text`, `A. text`, or `A: text`.
- For multiple-choice questions, `**Correct**` lists the label of every correct choice, such as `B`.
- `**Correct**` may be left out while the answer is not chosen yet. Such a question is not scored until it has a correct choice: the program, an AI model and an assistant leave it, and the key check says so.
- Several correct labels mean a student must pick all of them. To say so on the printed assignment, and to keep it before the answers are chosen, mark the question:
  - `- **Type**`
    - `- select all`
- A question marked `select all` prints "Select all that apply." and is graded that way with one correct label too. It needs `**Choices**`.
- A question cannot mix `**Choices**` with nested subquestions.

### Formatting Text

Question text may use light formatting. Only the printed assignment shows it;
the grading screens show the plain words.

- `**bold**` and `*italic*`
- `[text]{.underline}`
- `[text]{color=red}`, or both: `[text]{.underline color=red}`. Colors: black, gray, red, blue, green, purple, orange.

Text that is not meant as formatting prints as typed:

- A `*` only opens when the next character is not a space and the one before it is not a letter or digit, and only closes the other way round, so `2*3*4` and `a * b` stay as they are.
- Nothing between `$` signs is formatted (math is literal).
- A backslash prints the next character as typed: `\*`, `\[`, `\]`, `\{`, `\}`, `\$` and `\\`.
- A bracket with attributes that are not recognized prints as typed.

### Code and Pictures

A question or subquestion can show code and pictures. They print under its
text, before the space students write in, and are left out of what is cut
from each scan, except pictures marked `draw` (below).

````markdown
- (5 points) What does this code print?
  - **Code**
    ```python
    for i in range(3):
        print(i * i)
    ```
  - **Image**
    - ![Graph of f(x)](images/graph.png){width=60%}
````

- `**Code**` holds one fenced block. Its lines are kept exactly, including
  indentation, blank lines and lines starting with `-` or `##`. Graders see
  it as part of the question.
- `**Image**` holds one bullet per picture: `![description](path){width=N%}`.
  The width is the share of the question's width: 35% (small), 60% (medium,
  the default), 100% (full), or any size from 10% to 100%. Pictures never take
  more than 40% of the page's height.
- A picture students draw on, such as blank axes for a sketch or a diagram to
  label, adds `draw`: `![Axes](images/axes.png){width=60% draw}` (or tick
  **Students draw on this** in the editor). Its answer box then starts at that
  picture, so the drawing is cut out with the answer and reaches the grader.
  The boxes are set when the assignment is printed; for papers already
  scanned, move the box on the Outline page instead.
- Paths are relative. Add pictures with **Add picture** in the editor (or
  paste or drop them); they are stored as `assets/<name>`.
- A subquestion also shows its question's code and pictures while grading.

### Rubric

Use a `**Rubric**` section under a question or subquestion to define scoring criteria.

A **rubric item** is a grading category. Top-level rubric categories are fixed to:

- `Correct`
- `Partially Correct` (or `Partially Incorrect`)
- `Incorrect`

Each question/subquestion rubric must have **exactly one** of each top-level category.
It may also have one `Bonus`, whose points are added on top.

A point value is the score associated with a category or subitem. A rubric can use
one of two scoring modes:

- **Negative deductions** start from full credit. Use `Correct (+0)` and deduct
  points for weaker answers.
- **Positive awards** start from zero credit. Use `Correct (+N)`, where `N` is
  the question's point value, and award points for partial answers.

A single rubric cannot mix positive awards with negative deductions.

Supported formats:

- `Label (+N)`
- `Label (-N)`
- `Label: +N`
- `Label: -N`

`Correct` and `Incorrect` are exclusive shortcut rows in the grading UI. A direct
top-level `Partially Correct (+/-N)` value is also exclusive. Nested subitems
under `Partially Correct` are checklist rows, so graders can select multiple
items for partial credit or deductions, unless they are in a group with one
choice (see [Groups of Criteria](#groups-of-criteria)).

Weighted criteria are expressed as **subitems** under `Partially Correct`:

- Negative-deduction rubric:
  - `Correct (+0)`
  - `Partially Correct`
    - `Major issue (-3)`
    - `Minor issue (-2)`
  - `Incorrect (-5)`

- Positive-award rubric:
  - `Correct (+5)`
  - `Partially Correct`
    - `Mostly correct (+3)`
    - `Minor progress (+2)`
  - `Incorrect (+0)`

You may also put a direct value on a top-level category:

- Negative-deduction rubric:
  - `Correct (+0)`
  - `Partially Correct (-2)`
  - `Incorrect (-5)`

- Positive-award rubric:
  - `Correct (+5)`
  - `Partially Correct (+3)`
  - `Incorrect (+0)`

The criteria under `Partially Correct` **need not add up** to the question's
points. List the mistakes (or achievements) you expect, each with what it is
worth. A score never goes below 0 or above the question's points, whatever is
chosen together.

### Groups of Criteria

Criteria under `Partially Correct` can be put in named groups, such as one for
syntax and one for logic:

```md
- (10 points) Write a function that returns the largest number in a list.
  - **Rubric**
    - Correct (+0)
    - Partially Correct
      - **Group** Syntax
        - Missing semicolon (-1)
        - Missing return variable (-1)
      - **Group** Logic (pick one)
        - Mostly correct (-1)
        - Barely started (-3)
      - No comments (-1)
    - Incorrect (-10)
```

- Graders may choose any criteria of a group. With `(pick one)` they choose at
  most one: choosing another replaces it.
- A group has a name and no points of its own.
- A name is used once per rubric and does not contain ` - ` (a dash with
  spaces around it). Two groups may each have a criterion of the same name.
- Groups are optional, stand only under `Partially Correct`, and do not hold
  other groups. Criteria in no group can stand beside them.

### Award Checklist Example

```md
- (10 points) Convert decimal 5 to binary.
  - **Correct**
    - 101
  - **Rubric**
    - Correct (+10)
    - Partially Correct
      - Binary digits mostly correct (+7)
      - Shows conversion setup (+3)
    - Incorrect (+0)
```

### Deduction Checklist Example

```md
- (10 points) Convert decimal 5 to binary.
  - **Correct**
    - 101
  - **Rubric**
    - Correct (+0)
    - Partially Correct
      - Wrong binary digit (-3)
      - Incorrect place values (-7)
    - Incorrect (-10)
```

### Direct Partial Example

```md
- (10 points) Convert decimal 5 to binary.
  - **Correct**
    - 101
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-5)
    - Incorrect (-10)
```

### Comments

Any rubric option — a top-level `Correct`/`Incorrect`, a direct `Partially Correct`,
or a criterion — may carry a `**Comment**` bullet: feedback that goes with that
option. It is shown under the option while grading and is not copied into the
answer's feedback box. A group has no comment; its criteria do.

```md
- (10 points) Explain recursion.
  - **Rubric**
    - Correct (+0)
      - **Comment** Clear explanation of the base and recursive cases.
    - Partially Correct
      - Missing base case (-4)
        - **Comment** Remember to state the base case that stops the recursion.
      - Vague wording (-6)
    - Incorrect (-10)
      - **Comment** This does not describe recursion; see me in office hours.
```

Behavior:

- **Distinct from grader notes.** Other bullets under an option are notes on
  how to use it.
- **Optional.** An option without a `**Comment**` bullet shows none.
- The inline form (`**Comment** text`) shown above is canonical; the text
  round-trips onto one line when the QA file is re-saved.

### Learning Outcomes (`**Outcome**`)

Any question may be tagged with the learning outcomes it measures, using an
optional, repeatable `**Outcome**` bullet.

```md
- (10 points) Derive the recurrence for merge sort.
  - **Correct**
    - T(n) = 2T(n/2) + O(n)
  - **Outcome** CLO3
  - **Outcome** ABET-1
```

Three authoring forms are accepted and all mean the same thing:

```md
  - **Outcome** CLO3                  # inline, one per bullet (canonical)
  - **Outcomes** CLO1, CLO2           # comma-separated
  - **Outcomes**                      # nested
    - CLO1
    - CLO2
```

Behavior:

- **Optional and free-form.** The name is *your* vocabulary — `CLO3`,
  `ABET-2`, `Applies Bayes' rule`. It is never interpreted, and never
  normalized, so two outcomes you meant to keep apart stay apart.
- **Repeatable.** One question can serve several outcomes, and one outcome is
  normally spread across several questions — that is the point.
- **Subquestions inherit.** Tagging a multi-part question once applies the tag
  to every part; a part with its own `**Outcome**` overrides it.

  ```md
  - (6 points) Two-part question.
    - **Outcome** CLO2          # applies to (a)
    - (3 points) Part a.
      - **Correct**
        - ...
    - (3 points) Part b.
      - **Correct**
        - ...
      - **Outcome** CLO4        # overrides for (b)
  ```
- **Costs nothing when unused.** A QA file with no `**Outcome**` bullets is
  byte-identical after a load/save.

### Saved Rubric Labels

A grade keeps the labels of the chosen options. A criterion's label starts with
`Partially Correct` and, when it is in a group, the group's name:

- `Partially Correct - Wrong binary digit`
- `Partially Correct - Syntax - Missing semicolon`

Renaming a group, or moving a criterion into or out of one, keeps the grades
that chose it.

---

## Example: Single Version

```md
---
title: |
  Quiz 1: Shell/Linux Commands
  MATH 101: Introduction to Algebra
instructions: Closed book, closed notes.
questions_start_page: 1
---

- (50 points) What is the capital of France?
  - **Correct**
    - Paris
  - **Rubric**
    - Correct (+50)
    - Partially Correct
      - Country is correct but city is wrong (+30)
      - Correct country but no city answer (+20)
    - Incorrect (+0)

- (30 points) Answer all parts.
  - (15 points) What is 2 in binary?
    - **Correct**
      - 0b10
      - 10_2
    - **Rubric**
      - Correct (+0)
      - Partially Correct
        - Uses binary but wrong value (-3)
        - Binary process mostly incorrect (-12)
      - Incorrect (-15)
  - (15 points) What is 8 in hexadecimal?
    - **Correct**
      - 0x8
    - **Rubric**
      - Correct (+0)
      - Partially Correct (-5)
      - Incorrect (-15)

- (10 points) Which data structure is FIFO?
  - **Choices**
    - A) Stack
    - B) Queue
    - C) Tree
    - D) Graph
  - **Correct**
    - B
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-4)
    - Incorrect (-10)
```

## Example: Multiple Versions

```md
---
title: Quiz 1
instructions: Closed book, closed notes.
questions_start_page: 1
---

## Version A

- (10 points) Convert decimal 5 to binary.
  - **Correct**
    - 101

- (10 points) Answer both parts.
  - (5 points) Pick the even number.
    - **Choices**
      - A) 3
      - B) 4
      - C) 5
    - **Correct**
      - B

## Version B

- (10 points) Convert decimal 6 to binary.
  - **Correct**
    - 110
```
