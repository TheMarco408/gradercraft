//! Writing an answer key back to Markdown. Code and images are written by
//! [`super::media`].
//!
//! The form of every line is fixed, so a key that is read and written again
//! keeps its content (`parse(render(parse(x))) == parse(x)`).

use super::media::{QaCode, QaImage, render_code, render_image, render_placed_image};
use super::model::{QaChoice, QaDocument, QaQuestion, QaRubricItem, QaSubquestion, Space};
use super::points::{Points, format_points};
use super::rubric::group_name;
use super::text::{format_g_signed, rstrip, splitlines, strip};

/// How `**Space**` writes a value: `12 lines`, `1 line` or `rest of page`.
pub fn render_space(space: Space) -> String {
    match space {
        Space::RestOfPage => "rest of page".to_string(),
        Space::Lines(1) => "1 line".to_string(),
        Space::Lines(lines) => format!("{lines} lines"),
    }
}

/// One frontmatter field; a multi-line value is written as a `|` block.
pub(crate) fn render_frontmatter_field(lines: &mut Vec<String>, key: &str, value: &str) {
    if !value.contains('\n') && !["", "|"].contains(&strip(value)) {
        lines.push(format!("{key}: {}", strip(value)));
        return;
    }
    let multiline = value.contains('\n');
    lines.push(format!("{key}: {}", if multiline { "|" } else { "" }));
    if multiline {
        for line in value.split('\n') {
            // A line of just "---" would end the front matter.
            let line = if strip(line) == "---" { "----" } else { line };
            lines.push(format!("  {line}"));
        }
    } else {
        lines.push(format!("  {value}"));
    }
}

fn render_frontmatter(document: &QaDocument) -> String {
    let mut lines = vec!["---".to_string()];
    let present = |value: &Option<String>| value.as_deref().filter(|v| !v.is_empty()).is_some();

    if let Some(title) = document.title.as_deref().filter(|v| !v.is_empty()) {
        render_frontmatter_field(&mut lines, "title", title);
    }
    if let Some(text) = document.instructions.as_deref().filter(|v| !v.is_empty()) {
        render_frontmatter_field(&mut lines, "instructions", text);
    }
    if present(&document.continued_page_header) {
        lines.push(format!(
            "continued_page_header: {}",
            document.continued_page_header.as_deref().unwrap_or("")
        ));
    }
    lines.push(format!(
        "questions_start_page: {}",
        document.questions_start_page
    ));
    if let Some(date) = document.date.as_deref().filter(|v| !v.is_empty()) {
        render_frontmatter_field(&mut lines, "date", date);
    }
    if let Some(limit) = document.time_limit.as_deref().filter(|v| !v.is_empty()) {
        render_frontmatter_field(&mut lines, "time_limit", limit);
    }
    for (name, value) in printed_extras(document) {
        if !value.is_empty() {
            render_frontmatter_field(&mut lines, name, &value);
        }
    }
    lines.push("---".to_string());
    lines.push(String::new());
    lines.join("\n")
}

/// The front matter fields for what an assignment prints besides its
/// questions, in the order they are written, each with its value as text. An
/// empty value means the field is left out, as in a key that does not use it.
pub(crate) fn printed_extras(document: &QaDocument) -> [(&'static str, String); 12] {
    // Only "no" is written: showing them is what happens anyway.
    let shown = |show: bool| if show { "" } else { "no" }.to_string();
    [
        ("show_date", shown(document.show_date)),
        ("show_time_limit", shown(document.show_time_limit)),
        ("heading", document.heading.clone().unwrap_or_default()),
        (
            "heading_image",
            document
                .heading_image
                .as_ref()
                .map(render_image)
                .unwrap_or_default(),
        ),
        ("subtitle", document.subtitle.clone().unwrap_or_default()),
        (
            "instructions_image",
            document
                .instructions_image
                .as_ref()
                .map(render_placed_image)
                .unwrap_or_default(),
        ),
        (
            "blank_pages",
            match document.blank_pages {
                0 => String::new(),
                count => count.to_string(),
            },
        ),
        (
            "page_numbers",
            // The usual numbering is not written.
            if document.page_numbers.is_default() {
                String::new()
            } else {
                document.page_numbers.name().to_string()
            },
        ),
        ("footer", document.footer.clone().unwrap_or_default()),
        (
            "name_position",
            // The usual place under the title is not written.
            if document.name_position.is_default() {
                String::new()
            } else {
                document.name_position.name().to_string()
            },
        ),
        (
            "cover_page",
            if document.cover_page { "yes" } else { "" }.to_string(),
        ),
        (
            "formula_sheet",
            document.formula_sheet.clone().unwrap_or_default(),
        ),
    ]
}

/// `(5 points) prompt`, or `(1 point) prompt`.
fn render_prompt_with_points(prompt: &str, points: Points) -> String {
    let amount = format_points(points.value());
    let label = if amount == "1" {
        format!("({amount} point)")
    } else {
        format!("({amount} points)")
    };
    let text = strip(prompt);
    if text.is_empty() {
        label
    } else {
        format!("{label} {text}")
    }
}

/// A bullet; the lines after the first are indented to sit under it.
pub(crate) fn append_bullet(lines: &mut Vec<String>, indent: usize, text: &str) {
    let stripped = strip(text);
    if stripped.is_empty() {
        return;
    }
    let parts = splitlines(stripped);
    lines.push(format!("{}- {}", " ".repeat(indent), rstrip(parts[0])));
    for continuation in &parts[1..] {
        lines.push(format!(
            "{}{}",
            " ".repeat(indent + 2),
            rstrip(continuation)
        ));
    }
}

fn render_answers(lines: &mut Vec<String>, answers: &[String], indent: usize) {
    if answers.is_empty() {
        return;
    }
    append_bullet(lines, indent, "**Correct**");
    for answer in answers {
        append_bullet(lines, indent + 2, answer);
    }
}

pub(crate) fn render_choices(lines: &mut Vec<String>, choices: &[QaChoice], indent: usize) {
    if choices.is_empty() {
        return;
    }
    append_bullet(lines, indent, "**Choices**");
    for choice in choices {
        // A choice left blank in an editor is saved under a name: the format needs text.
        let text = match strip(&choice.text) {
            "" => format!("Choice {}", choice.label),
            text => text.to_string(),
        };
        append_bullet(lines, indent + 2, &format!("{}) {text}", choice.label));
    }
}

/// The mark of a "select all that apply" question. It is written only for
/// that, so every other key is written as before.
pub(crate) fn render_select_all(lines: &mut Vec<String>, select_all: bool, indent: usize) {
    if select_all {
        append_bullet(lines, indent, "**Type**");
        append_bullet(lines, indent + 2, "select all");
    }
}

fn render_correct_choice(
    lines: &mut Vec<String>,
    correct_choice_label: Option<&str>,
    correct_choice_labels: &[String],
    indent: usize,
) {
    let labels: Vec<&str> = if !correct_choice_labels.is_empty() {
        correct_choice_labels.iter().map(String::as_str).collect()
    } else {
        correct_choice_label
            .filter(|label| !label.is_empty())
            .into_iter()
            .collect()
    };
    if labels.is_empty() {
        return;
    }
    append_bullet(lines, indent, "**Correct**");
    for label in labels {
        append_bullet(lines, indent + 2, label);
    }
}

fn render_points_delta(points_delta: f64) -> String {
    format_g_signed(points_delta)
}

fn render_rubric_comment(lines: &mut Vec<String>, comment: Option<&str>, indent: usize) {
    let Some(comment) = comment else { return };
    if strip(comment).is_empty() {
        return;
    }
    append_bullet(lines, indent, &format!("**Comment** {}", strip(comment)));
}

pub(crate) fn render_rubric(lines: &mut Vec<String>, rubric_items: &[QaRubricItem], indent: usize) {
    if rubric_items.is_empty() {
        return;
    }
    append_bullet(lines, indent, "**Rubric**");
    for item in rubric_items {
        let item_text = match item.points_delta {
            Some(delta) => format!("{} ({})", item.label, render_points_delta(delta)),
            None => item.label.clone(),
        };
        append_bullet(lines, indent + 2, &item_text);

        render_rubric_comment(lines, item.default_comment.as_deref(), indent + 4);
        for note in &item.notes {
            append_bullet(lines, indent + 4, note);
        }

        render_criteria(lines, &item.subitems, indent + 4);
    }
}

/// The criteria and groups under a category, or the criteria of one group.
fn render_criteria(lines: &mut Vec<String>, items: &[QaRubricItem], indent: usize) {
    for (index, item) in items.iter().enumerate() {
        if item.group {
            // A group left without a name in an editor is saved under one.
            let name = match group_name(&item.label) {
                name if name.is_empty() => format!("Group {}", index + 1),
                name => name,
            };
            let rule = if item.pick_one { " (pick one)" } else { "" };
            append_bullet(lines, indent, &format!("**Group** {name}{rule}"));
            for note in &item.notes {
                append_bullet(lines, indent + 2, note);
            }
            render_criteria(lines, &item.subitems, indent + 2);
            continue;
        }
        let Some(delta) = item.points_delta else {
            continue;
        };
        // A criterion left blank in an editor is saved under a name.
        let label = match strip(&item.label) {
            "" => format!("Criterion {}", index + 1),
            label => label.to_string(),
        };
        append_bullet(
            lines,
            indent,
            &format!("{label} ({})", render_points_delta(delta)),
        );
        render_rubric_comment(lines, item.default_comment.as_deref(), indent + 2);
        for note in &item.notes {
            append_bullet(lines, indent + 2, note);
        }
    }
}

pub(crate) fn render_outcomes(lines: &mut Vec<String>, outcomes: &[String], indent: usize) {
    for outcome in outcomes {
        if !strip(outcome).is_empty() {
            append_bullet(lines, indent, &format!("**Outcome** {}", strip(outcome)));
        }
    }
}

pub(crate) fn render_code_section(
    lines: &mut Vec<String>,
    code: Option<&QaCode>,
    indent: usize,
    heading: &str,
) {
    let Some(code) = code else { return };
    if strip(&code.text).is_empty() {
        return;
    }
    append_bullet(lines, indent, heading);
    for line in render_code(code) {
        if line.is_empty() {
            lines.push(String::new());
        } else {
            lines.push(format!("{}{line}", " ".repeat(indent + 2)));
        }
    }
}

pub(crate) fn render_layout(
    lines: &mut Vec<String>,
    space: Option<Space>,
    indent: usize,
    new_page: bool,
) {
    if new_page {
        append_bullet(lines, indent, "**New page**");
    }
    let Some(space) = space else { return };
    append_bullet(lines, indent, "**Space**");
    append_bullet(lines, indent + 2, &render_space(space));
}

pub(crate) fn render_images(
    lines: &mut Vec<String>,
    images: &[QaImage],
    indent: usize,
    heading: &str,
) {
    if images.is_empty() {
        return;
    }
    append_bullet(lines, indent, heading);
    for image in images {
        append_bullet(lines, indent + 2, &render_image(image));
    }
}

fn render_answer_media(
    lines: &mut Vec<String>,
    images: &[QaImage],
    code: Option<&QaCode>,
    indent: usize,
) {
    render_images(lines, images, indent, "**Answer image**");
    render_code_section(lines, code, indent, "**Answer code**");
}

pub(crate) fn render_subquestion(
    lines: &mut Vec<String>,
    subquestion: &QaSubquestion,
    indent: usize,
) {
    append_bullet(
        lines,
        indent,
        &render_prompt_with_points(&subquestion.prompt, subquestion.points),
    );
    let inner = indent + 2;
    render_code_section(lines, subquestion.code.as_ref(), inner, "**Code**");
    render_images(lines, &subquestion.images, inner, "**Image**");
    render_layout(lines, subquestion.space, inner, false);
    render_select_all(lines, subquestion.select_all, inner);
    render_choices(lines, &subquestion.choices, inner);
    render_correct_choice(
        lines,
        subquestion.correct_choice_label.as_deref(),
        &subquestion.correct_choice_labels,
        inner,
    );
    render_answers(lines, &subquestion.answers, inner);
    render_answer_media(
        lines,
        &subquestion.answer_images,
        subquestion.answer_code.as_ref(),
        inner,
    );
    render_rubric(lines, &subquestion.rubric, inner);
    render_outcomes(lines, &subquestion.outcomes, inner);
}

pub(crate) fn render_question(lines: &mut Vec<String>, question: &QaQuestion, indent: usize) {
    append_bullet(
        lines,
        indent,
        &render_prompt_with_points(&question.prompt, question.points),
    );
    let inner = indent + 2;
    render_code_section(lines, question.code.as_ref(), inner, "**Code**");
    render_images(lines, &question.images, inner, "**Image**");
    render_layout(lines, question.space, inner, question.new_page);
    render_select_all(lines, question.select_all, inner);
    render_choices(lines, &question.choices, inner);
    render_correct_choice(
        lines,
        question.correct_choice_label.as_deref(),
        &question.correct_choice_labels,
        inner,
    );
    render_answers(lines, &question.answers, inner);
    render_answer_media(
        lines,
        &question.answer_images,
        question.answer_code.as_ref(),
        inner,
    );
    render_rubric(lines, &question.rubric, inner);
    render_outcomes(lines, &question.outcomes, inner);

    for subquestion in &question.subquestions {
        render_subquestion(lines, subquestion, inner);
    }
}

fn render_questions(lines: &mut Vec<String>, questions: &[QaQuestion]) {
    for (index, question) in questions.iter().enumerate() {
        render_question(lines, question, 0);
        if index + 1 < questions.len() {
            lines.push(String::new());
        }
    }
}

/// The answer key as Markdown text.
pub fn render_qa_markdown(document: &QaDocument) -> String {
    let mut lines = vec![render_frontmatter(document)];

    if !document.version_questions.is_empty() {
        let order: Vec<&String> = if document.versions.is_empty() {
            document.version_questions.keys().collect()
        } else {
            document.versions.iter().collect()
        };
        for (index, version) in order.iter().enumerate() {
            lines.push(format!("## Version {version}"));
            lines.push(String::new());
            let questions = document
                .version_questions
                .get(version)
                .map_or(&[][..], Vec::as_slice);
            render_questions(&mut lines, questions);
            if index + 1 < order.len() {
                lines.push(String::new());
            }
        }
    } else {
        render_questions(&mut lines, &document.questions);
    }

    format!("{}\n", rstrip(&lines.join("\n")))
}
