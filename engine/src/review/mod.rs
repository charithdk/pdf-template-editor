//! Looks for everything that stands in the way of a good PDF: what keeps a template from making one, which standards its
//! PDFs can't follow, and what makes them hard to read for some people.

mod contrast;
mod pages;
mod places;

use crate::conditions::Condition;
use crate::data::clean;
use crate::error::{Problem, no_font_has};
use crate::fonts::Fonts;
use crate::format::Format;
use crate::images::Images;
use crate::layout::Pages;
use crate::layout::page::Page;
use crate::pdf::options::STANDARDS;
use crate::template::{Block, Color, Input, InputType, Template, Words, find_input};
use contrast::{contrast, shade};
use pages::{Flaw, Found, PageCheck};
use places::Places;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The standards for PDFs that everybody can use.
const ACCESSIBLE: &[&str] = &["PDF/UA-1", "PDF/UA-2"];
/// Shorter documents don't need any headings.
const PAGES_WITHOUT_HEADINGS: usize = 2;
/// Text with less contrast than this can't be seen at all.
const INVISIBLE: f64 = 1.1;

/// What PDFs from a template are like.
#[derive(Debug, PartialEq, Serialize)]
pub struct Review {
    /// The standards that they can follow.
    pub standards: Vec<&'static str>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    #[serde(flatten)]
    pub problem: Problem,
    pub level: Level,
    /// An error keeps PDFs from following these standards, or from being made at all if there are none. A warning only
    /// does so with some data.
    pub standards: &'static [&'static str],
    /// More places with the same problem.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also_at: Vec<String>,
    /// The nearest shade of the colour that can be read well, if that is the problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_color: Option<Color>,
    /// The style that the colour comes from, if it can be read well nowhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    /// The PDF can be made, but some people could have trouble with it.
    Warning,
}

/// What there is to look at.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    pub template: &'a Template,
    /// The pages with the sample data. Everything is there once.
    pub pages: &'a Pages,
    /// The headers and footers that none of these pages has.
    pub missing: &'a [Page],
    pub fonts: &'a Fonts,
    pub images: &'a Images,
}

/// Whether there is something in a text once the data is filled in.
enum Presence<'a> {
    Always,
    /// Not if all of these inputs are missing.
    Unless(Vec<&'a str>),
    Never,
}

impl Finding {
    fn new(level: Level, standards: &'static [&'static str], problem: Problem) -> Finding {
        Finding { problem, level, standards, also_at: Vec::new(), suggested_color: None, style: None }
    }

    /// Something that nobody can make a PDF with.
    fn mistake(problem: Problem) -> Finding {
        Finding::new(Level::Error, &[], problem)
    }

    fn hint(problem: Problem) -> Finding {
        Finding::new(Level::Warning, &[], problem)
    }

    /// How serious it is, counted from the worst.
    fn rank(&self) -> usize {
        match (self.level, self.standards.is_empty()) {
            (Level::Error, true) => 0,
            (Level::Error, false) => 1,
            (Level::Warning, false) => 2,
            (Level::Warning, true) => 3,
        }
    }
}

/// `mistakes` are the ones that are known already.
pub fn review(subject: Subject, mistakes: Vec<Problem>) -> Review {
    let template = subject.template;
    let (first, even) = (template.first_page.as_ref(), template.even_pages.as_ref());
    // In the order of the numbers that stories have.
    let places = [
        Places::of(&template.body, "body"),
        Places::of(&template.header, "header"),
        Places::of(&template.footer, "footer"),
        Places::of(first.map_or(&[], |first| &first.header), "firstPage.header"),
        Places::of(first.map_or(&[], |first| &first.footer), "firstPage.footer"),
        Places::of(even.map_or(&[], |even| &even.header), "evenPages.header"),
        Places::of(even.map_or(&[], |even| &even.footer), "evenPages.footer"),
    ];
    let mut findings = damaged_images(subject, &places);
    let existing = template.body.iter().position(has_existing_page);
    if let Some(index) = existing {
        let message = "A PDF with pages of an existing PDF can't claim to follow PDF/A or PDF/UA";
        let problem = Problem::new(format!("body[{index}]"), "existing-pages", message);
        findings.push(Finding::new(Level::Error, &STANDARDS, problem));
    } else {
        findings.extend(title(template));
        findings.extend(descriptions(template, &places[0]));
        findings.extend(structure(subject, &places[0]));
    }
    findings.extend(texts(subject, &places, &mistakes, existing.is_none()));
    findings.splice(0..0, mistakes.into_iter().map(Finding::mistake));
    findings.sort_by_key(Finding::rank);

    let is_possible = |standard: &&str| {
        let mut errors = findings.iter().filter(|finding| finding.level == Level::Error);
        let is_ruled_out = errors.any(|finding| finding.standards.is_empty() || finding.standards.contains(standard));
        // The other one is for files with attachments.
        !is_ruled_out && (*standard != "PDF/A-4" || template.attachments.is_empty())
    };
    Review { standards: STANDARDS.into_iter().filter(is_possible).collect(), findings }
}

fn has_existing_page(block: &Block) -> bool {
    match block {
        Block::PdfPage(_) => true,
        Block::Section(section) => section.content.iter().any(has_existing_page),
        _ => false,
    }
}

/// Image files that can't be read to the end. Only their start is looked at when they're added.
fn damaged_images<'a>(Subject { images, .. }: Subject, places: &[Places<'a>]) -> Vec<Finding> {
    let mut damaged: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for place in places.iter().flat_map(Places::images) {
        if let Some(source) = &place.item.source
            && images.get(source).is_some_and(|image| image.encoded().is_none())
        {
            damaged.entry(source).or_default().push(place.path);
        }
    }
    let finding = |(source, mut paths): (&str, Vec<String>)| {
        let problem = Problem::new(paths.remove(0), "bad-image", format!("The image {source} is damaged"));
        Finding { also_at: paths, ..Finding::mistake(problem) }
    };
    damaged.into_iter().map(finding).collect()
}

fn title(template: &Template) -> Option<Finding> {
    if !clean(&template.title).trim().is_empty() {
        return None;
    }
    let (level, message) = match presence(&template.details.title, &template.inputs, &[]) {
        Presence::Always => return None,
        Presence::Unless(inputs) => {
            let message =
                format!("The title is empty if the data has no {}, but an accessible PDF needs one", or(&inputs));
            (Level::Warning, message)
        }
        Presence::Never => (Level::Error, "An accessible PDF needs a title, and the template has none".into()),
    };
    Some(Finding::new(level, ACCESSIBLE, Problem::new("title", "missing-title", message)))
}

/// Images and fields that somebody who can't see them learns nothing about. Barcodes that have something in them always
/// have a description.
fn descriptions(template: &Template, body: &Places) -> Vec<Finding> {
    let mut findings = Vec::new();
    for place in body.images().into_iter().filter(|place| !place.item.decorative) {
        let name = place.item.variable.as_ref().or(place.item.source.as_ref()).map_or("an image", String::as_str);
        let (level, message) = match presence(&place.item.alt, &template.inputs, &place.conditions) {
            Presence::Always => continue,
            Presence::Unless(inputs) => {
                let inputs = or(&inputs);
                let message = format!(
                    "The description of {name} is empty if the data has no {inputs}, but an accessible PDF needs one for every image"
                );
                (Level::Warning, message)
            }
            Presence::Never => {
                let message = format!(
                    "An accessible PDF needs a description of every image, or a note that it's decorative. {name} has neither"
                );
                (Level::Error, message)
            }
        };
        findings.push(Finding::new(level, ACCESSIBLE, Problem::new(place.path, "missing-description", message)));
    }
    // Fields with the same name are one field, such as the radio buttons that belong together.
    let mut fields: Vec<(&str, Finding)> = Vec::new();
    for place in body.fields() {
        let name = &*place.item.name;
        let (level, message) = match presence(&place.item.label, &template.inputs, &place.conditions) {
            Presence::Always => continue,
            Presence::Unless(inputs) => {
                let inputs = or(&inputs);
                let message = format!(
                    "The label of {name} is empty if the data has no {inputs}, but an accessible PDF needs one for every field"
                );
                (Level::Warning, message)
            }
            Presence::Never => {
                let message = format!(
                    "An accessible PDF needs a label for every field, which says what to fill in. {name} has none"
                );
                (Level::Error, message)
            }
        };
        match fields.iter_mut().find(|(other, finding)| *other == name && finding.level == level) {
            Some((_, finding)) => finding.also_at.push(place.path),
            None => {
                let problem = Problem::new(place.path, "missing-label", message);
                fields.push((name, Finding::new(level, ACCESSIBLE, problem)));
            }
        }
    }
    findings.extend(fields.into_iter().map(|(_, finding)| finding));
    findings
}

/// What helps people to find their way if they can't see the page.
fn structure(Subject { template, pages, .. }: Subject, body: &Places) -> Vec<Finding> {
    let mut findings = Vec::new();
    for place in &body.tables {
        let table = place.item;
        if table.lacks_headings() {
            let message = "The table has no heading row and no heading column, so people who can't see it won't know what a cell is about. If it only puts things next to each other, it should be marked as layout";
            findings.push(Finding::hint(Problem::new(&place.path, "missing-table-heading", message)));
        }
    }
    let is_heading = |style: &str| template.styles.get(style).is_some_and(|style| style.role.level() > 0);
    let has_headings =
        body.paragraphs.iter().any(|place| is_heading(&place.item.style) && !place.item.content.is_empty());
    let count = pages.pages.len();
    if count > PAGES_WITHOUT_HEADINGS && !has_headings {
        let message = format!(
            "The document has {count} pages and no headings, so people can't jump to what they are looking for. Headings are paragraphs in the style of a heading"
        );
        findings.push(Finding::hint(Problem::new("body", "missing-headings", message)));
    }
    findings
}

/// Letters that can't be printed, and those that are hard to read.
fn texts(subject: Subject, places: &[Places], mistakes: &[Problem], is_tagged: bool) -> Vec<Finding> {
    let Subject { template, pages, missing, fonts, .. } = subject;
    let mut check = PageCheck::new(fonts, places);
    check.run(pages, missing);
    let mut findings = too_long(subject, places);
    let is_known = |problem: &Problem| mistakes.iter().any(|mistake| mistake.path.starts_with(&problem.path));
    findings.extend(check.problems.iter().filter(|problem| !is_known(problem)).cloned().map(Finding::hint));
    for Found { flaw, quote, letters, spots } in &check.found {
        let mut paths = spots.iter().map(|spot| check.path(*spot));
        let path = paths.next().unwrap_or_default();
        let mut finding = match flaw {
            Flaw::MissingLetters { is_sample } => {
                let mut known = BTreeSet::new();
                let different: Vec<&String> = letters.iter().filter(|letter| known.insert(*letter)).collect();
                let place = if *is_sample { "The sample data" } else { "The template's text" };
                let problem = Problem::new(path, "missing-letter", no_font_has(place, &different));
                if *is_sample { Finding::hint(problem) } else { Finding::mistake(problem) }
            }
            Flaw::PrivateSigns { .. } if !is_tagged => continue,
            Flaw::PrivateSigns { font } => {
                let sign = letters.iter().flat_map(|letter| letter.chars()).next().map_or(0, u32::from);
                let message = format!(
                    "Signs such as U+{sign:04X} mean nothing without the font {font}, so screen readers skip them. Anything that people have to know should also be there in words"
                );
                Finding::hint(Problem::new(path, "private-sign", message))
            }
            Flaw::Faint { color, ground, needed, style } => {
                let style = style.filter(|style| !check.clear_styles.contains(style));
                let what = match style.and_then(|style| template.styles.get(style)) {
                    Some(style) => format!("Text in the style \"{}\"", style.name),
                    None => format!("\"{quote}\""),
                };
                let better = shade(*color, *ground, *needed);
                let contrast = contrast(*color, *ground);
                // Rounded down, or it could look like enough.
                let rounded = (contrast * 10.0).floor() / 10.0;
                let how = if contrast < INVISIBLE { "can't be seen" } else { "is hard to read" };
                let message = format!(
                    "{what} {how}. Its contrast to what is behind it is {rounded} : 1, and people with weak eyesight need {needed} : 1. The colour {better} would do"
                );
                Finding {
                    suggested_color: Some(better),
                    style: style.map(str::to_string),
                    ..Finding::hint(Problem::new(path, "low-contrast", message))
                }
            }
        };
        finding.also_at = paths.collect();
        findings.push(finding);
    }
    findings
}

/// Text boxes grow with their text, but they are never broken.
fn too_long(Subject { template, pages, .. }: Subject, places: &[Places]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for placed in pages.pages.iter().flat_map(|sheet| &sheet.body.objects) {
        if !placed.object.text.items.is_empty()
            && placed.object.height > template.page.height
            && let Some(place) = places[0].objects.get(placed.index)
        {
            let message = "The text in this text box is longer than a page";
            findings.push(Finding::mistake(Problem::new(&place.path, "too-long", message)));
        }
    }
    findings
}

/// `conditions` have to be met so that the text is there.
fn presence<'a>(words: &'a Words, inputs: &[Input], conditions: &[&Condition]) -> Presence<'a> {
    let mut optional = Vec::new();
    for part in &words.0 {
        let Some(name) = &part.variable else {
            match clean(part.text.as_deref().unwrap_or_default()).trim() {
                "" => continue,
                _ => return Presence::Always,
            }
        };
        let Some(input) = find_input(inputs, name).map(|found| found.input) else { continue };
        // Nobody can leave out a required input, but "no" can stand for no text.
        let is_silent = matches!(&part.format, Some(Format::Boolean(words)) if words.is_silent());
        if input.required && !(input.kind == InputType::Boolean && is_silent) {
            return Presence::Always;
        }
        if !optional.contains(&name.as_str()) {
            optional.push(name);
        }
    }
    if optional.is_empty() {
        Presence::Never
    } else if conditions.iter().all(|condition| condition.can_be_met_without(&optional)) {
        Presence::Unless(optional)
    } else {
        Presence::Always
    }
}

/// Names in a sentence that says what isn't there.
fn or(names: &[&str]) -> String {
    names.join(" and no ")
}
