# Writing an answer key for GraderCraft

You are helping a teacher with `qa.md`, the answer key GraderCraft grades
with. This folder holds no student work.

**Your task:** {task}

Run GraderCraft as:

```
{og}
```

Below, `og` stands for that whole command.

## Steps

1. Read `qa-format.md` (the format, with examples) and the files named above.
2. Every question needs its points, its correct answer(s), and a rubric with
   Correct, Partially Correct and Incorrect. Change only what your task asks
   for, and keep everything else as it is. `name_position` and `cover_page`
   are the teacher's page setup: leave them unchanged unless your task asks
   for them.
   Partial-credit options must all give points, or all take points off.
3. Run `og agent check-key qa.md` and fix every **error**. Then read each
   **warning**: fix it, or tell the teacher why it is intended.
4. Do not guess. If nothing settles a question's answer, or two sources
   disagree, leave the answer blank and tell the teacher.

## When you are done

Tell the teacher what you wrote, which questions you were unsure of, and
any warnings left. They check the key in GraderCraft and store it themselves.

Write only inside this folder.
