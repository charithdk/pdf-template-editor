//! Takes the content of a page apart.
//!
//! A page is one long program. A colour, a font or a position that one instruction sets counts for all that follow, no
//! matter which line or table they belong to. To move or replace one part of the page and leave the others alone, each
//! part has to work without what comes before it. So this runs the program and turns every instruction that paints
//! something into an atom, which knows everything that it depends on.

use crate::accents;
use crate::document::{Document, Paper, is_blank};
use crate::fields::{self, Look, Written};
use crate::pen::{Pen, as_name, as_number, numbers};
use crate::resources::{Change, Kind as Resource, Recipe, Registry, Value, identity, matrix_of, moved};
use crate::write::{push, push_matrix, push_number, push_points, push_string};
use hayro_font::{CharCode, Font, FontGlyph, hayro_cmap::BfString};
use hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Object, ObjectIdentifier, Stream};
use hayro_interpret::hayro_syntax::page::{Page, Resources};
use hayro_interpret::kurbo::{Affine, BezPath, PathEl, PathSeg, Point, Rect, Shape, Vec2};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

/// Forms can contain others. More than this is a mistake in the file.
const MAX_DEPTH: usize = 20;
/// Maps and technical drawings can have far more parts than anyone would edit. They stay one picture.
const MAX_ATOMS: usize = 60_000;
const MAX_INSTRUCTIONS: usize = 2_000_000;
/// How long the settings of all parts can be together, in bytes. Going through more would take too long, if thousands of
/// parts are inside a complicated outline.
const MAX_SETTINGS: u64 = 4 << 30;
/// Less of a word that's cut off can't be recognised.
const SEEN: f64 = 0.15;

/// Something that one instruction of a page paints.
pub struct Atom {
    pub kind: Kind,
    /// What it covers. All positions are in points from the bottom left corner of the page.
    pub bounds: Rect,
    /// Text that was recognised in a scan, or something on a layer that is off.
    pub hidden: bool,
    /// How much of what's below shows through its areas and letters. 1 is nothing.
    pub opacity: f64,
    setup: Setup,
}

pub enum Kind {
    Word(Word),
    Path(Path),
    /// Images, gradients and drawings that stay in one piece, with their instructions.
    Picture(Vec<u8>),
}

/// Letters without a space or a gap between them, and the spaces that follow.
pub struct Word {
    pub letters: Range<usize>,
    /// Counts in `Content::fonts`.
    pub font: usize,
    /// The height of an em.
    pub size: f64,
    /// The width of an em divided by its height.
    pub stretch: f64,
    /// How far the letters lean to the right, for each unit of height.
    pub slant: f64,
    /// Whether it's written from left to right, like almost everything.
    pub is_upright: bool,
    /// The width of lines around the letters, relative to the size. Programs make text bold like this.
    pub outline: f64,
    matrix: Affine,
    /// The content of a `TJ` array.
    codes: Vec<u8>,
    /// How far it is from the word before, if both came from the same instruction.
    follows: Option<f64>,
}

pub struct Letter {
    /// Usually one character, but ligatures have several. Accents are part of the letter that they belong to, and don't
    /// have a text of their own then.
    pub text: Rc<str>,
    pub code: CharCode,
    pub x: f64,
    pub y: f64,
    /// The width, without extra space.
    pub advance: f64,
}

pub struct Path {
    pub path: BezPath,
    pub fill: Option<Rule>,
    /// The width of the lines.
    pub stroke: Option<f64>,
    /// The instructions, if the lines are wider in one direction than in the other.
    own: Option<Vec<u8>>,
}

impl Path {
    /// Whether its points are positions on the page, so that parts of it can move.
    pub fn can_stretch(&self) -> bool {
        self.own.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    NonZero,
    EvenOdd,
}

/// What an atom needs before its own instructions. These are numbers of texts, so that equal ones are easy to find.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Setup {
    base: usize,
    fill: Option<usize>,
    stroke: Option<usize>,
    text: Option<usize>,
}

pub struct UsedFont {
    pub dict: Dict<'static>,
    pub font: Font<'static>,
    glyphs: HashMap<(u32, u8), Rc<Glyph>>,
    /// The codes of all letters, once someone has asked for them.
    codes: Option<HashMap<char, CharCode>>,
}

struct Glyph {
    text: Rc<str>,
    /// In thousandths of an em, like the bounds.
    advance: Vec2,
    displacement: Vec2,
    bounds: Rect,
}

/// The parts of a page.
#[derive(Default)]
pub struct Content {
    pub atoms: Vec<Atom>,
    pub letters: Vec<Letter>,
    pub fonts: Vec<UsedFont>,
    pub registry: Registry,
    texts: Vec<Vec<u8>>,
}

/// Settings by their names in `gs`, each with a text that is the same for equal ones.
type Settings = BTreeMap<Vec<u8>, (Vec<u8>, Change)>;

#[derive(Clone)]
struct State {
    matrix: Affine,
    fill: Option<Rc<str>>,
    fill_space: Rc<str>,
    stroke: Option<Rc<str>>,
    stroke_space: Rc<str>,
    line: Line,
    /// Transparency and other settings that aren't the default.
    extra: Rc<Settings>,
    clip: Rect,
    /// Instructions for everything that cuts something off and isn't a rectangle.
    clips: Rc<Vec<u8>>,
    text: TextState,
}

#[derive(Clone)]
struct Line {
    width: f64,
    cap: i64,
    join: i64,
    miter: f64,
    dash: Rc<Vec<f64>>,
    phase: f64,
}

#[derive(Clone)]
struct TextState {
    font: Option<usize>,
    size: f64,
    letter_space: f64,
    word_space: f64,
    scale: f64,
    leading: f64,
    rise: f64,
    mode: i64,
    matrix: Affine,
    line: Affine,
}

struct Interpreter<'d> {
    document: &'d Document,
    content: Content,
    known: HashMap<Vec<u8>, usize>,
    fonts: HashMap<Vec<u8>, Option<usize>>,
    state: State,
    stack: Vec<State>,
    /// Marks around the instructions. Those that belong to a layer have a name.
    marks: Vec<Option<String>>,
    /// How many of them belong to a layer that is off.
    off: Vec<bool>,
    pen: Pen,
    clip: Option<Rule>,
    text_clip: Vec<u8>,
    text_clip_bounds: Option<Rect>,
    /// The forms that it's in.
    inside: Vec<ObjectIdentifier>,
    /// How many instructions it has followed.
    count: usize,
    /// The length of the settings of all atoms.
    settings: u64,
    /// Matrix at the start of the form or page, which patterns are relative to.
    origin: Affine,
}

/// Takes a page apart. If something on it can't be understood, there is no result, and the page has to stay as it is.
pub fn take_apart(document: &Document, page: &'static Page<'static>, paper: &Paper) -> Option<Content> {
    let mut interpreter = Interpreter::new(document, paper);
    let start = interpreter.state.clone();
    let resources = Rc::new(page.resources().clone());
    interpreter.run(page.page_stream().unwrap_or_default(), &resources)?;
    interpreter.annotations(page, &resources, &start)?;
    accents::join(&mut interpreter.content);
    Some(interpreter.content)
}

/// Only what notes, form fields and so on add to a page.
pub fn take_annotations(document: &Document, page: &'static Page<'static>, paper: &Paper) -> Option<Content> {
    let mut interpreter = Interpreter::new(document, paper);
    let start = interpreter.state.clone();
    interpreter.annotations(page, &Rc::new(page.resources().clone()), &start)?;
    Some(interpreter.content)
}

impl<'d> Interpreter<'d> {
    fn new(document: &'d Document, paper: &Paper) -> Self {
        let [width, height] = paper.size;
        let state = State {
            matrix: paper.matrix,
            fill: Some("0 g".into()),
            fill_space: "/DeviceGray cs".into(),
            stroke: Some("0 G".into()),
            stroke_space: "/DeviceGray CS".into(),
            line: Line { width: 1.0, cap: 0, join: 0, miter: 10.0, dash: Rc::default(), phase: 0.0 },
            extra: Rc::default(),
            clip: Rect::new(0.0, 0.0, width, height),
            clips: Rc::default(),
            text: TextState {
                font: None,
                size: 1.0,
                letter_space: 0.0,
                word_space: 0.0,
                scale: 1.0,
                leading: 0.0,
                rise: 0.0,
                mode: 0,
                matrix: Affine::IDENTITY,
                line: Affine::IDENTITY,
            },
        };
        Interpreter {
            document,
            content: Content::default(),
            known: HashMap::new(),
            fonts: HashMap::new(),
            state,
            stack: Vec::new(),
            marks: Vec::new(),
            off: Vec::new(),
            pen: Pen::default(),
            clip: None,
            text_clip: Vec::new(),
            text_clip_bounds: None,
            inside: Vec::new(),
            count: 0,
            settings: 0,
            origin: paper.matrix,
        }
    }

    fn annotations(&mut self, page: &Page<'static>, resources: &Rc<Resources<'static>>, start: &State) -> Option<()> {
        for annotation in page.raw().get::<Array>(b"Annots").unwrap_or_default().iter::<Dict>() {
            self.state = start.clone();
            self.annotation(&annotation, resources)?;
        }
        Some(())
    }

    fn run(&mut self, content: &'static [u8], resources: &Rc<Resources<'static>>) -> Option<()> {
        let floor = self.stack.len();
        let marks = self.marks.len();
        let mut instructions = UntypedIter::new(content);
        while let Some(instruction) = instructions.next() {
            self.count += 1;
            if self.count > MAX_INSTRUCTIONS {
                return None;
            }
            let operands: Vec<&Object<'static>> = instruction.operands().collect();
            self.instruction(instruction.operator, &operands, resources, floor)?;
        }
        self.pen.path = BezPath::new();
        self.clip = None;
        if self.stack.len() > floor {
            self.state = self.stack[floor].clone();
            self.stack.truncate(floor);
        }
        self.marks.truncate(marks);
        self.off.truncate(marks);
        Some(())
    }

    fn instruction(
        &mut self,
        operator: &[u8],
        operands: &[&Object<'static>],
        resources: &Rc<Resources<'static>>,
        floor: usize,
    ) -> Option<()> {
        let number = |i: usize| operands.get(i).and_then(|operand| as_number(operand));
        let name = operands.last().and_then(|operand| as_name(operand));
        match operator {
            _ if self.pen.follow(operator, operands) => {}

            b"q" => {
                if self.stack.len() < 1000 {
                    self.stack.push(self.state.clone());
                }
            }
            b"Q" => {
                if self.stack.len() > floor {
                    self.state = self.stack.pop()?;
                }
            }
            b"cm" => {
                if let Some(matrix) = numbers(operands) {
                    self.state.matrix *= Affine::new(matrix);
                }
            }

            b"w" => self.state.line.width = number(0).unwrap_or(1.0),
            b"J" => self.state.line.cap = number(0).unwrap_or(0.0) as i64,
            b"j" => self.state.line.join = number(0).unwrap_or(0.0) as i64,
            b"M" => self.state.line.miter = number(0).unwrap_or(10.0),
            b"d" => {
                if let [Object::Array(dash), phase] = operands {
                    self.dash(dash, as_number(phase).unwrap_or(0.0));
                }
            }
            b"gs" => {
                if let Some(settings) = name.and_then(|name| resources.get_ext_g_state(name)) {
                    self.settings(&settings, resources);
                }
            }

            b"n" => self.paint(None, false)?,
            b"S" => self.paint(None, true)?,
            b"s" => {
                self.pen.close();
                self.paint(None, true)?;
            }
            b"f" | b"F" => self.paint(Some(Rule::NonZero), false)?,
            b"f*" => self.paint(Some(Rule::EvenOdd), false)?,
            b"B" => self.paint(Some(Rule::NonZero), true)?,
            b"B*" => self.paint(Some(Rule::EvenOdd), true)?,
            b"b" => {
                self.pen.close();
                self.paint(Some(Rule::NonZero), true)?;
            }
            b"b*" => {
                self.pen.close();
                self.paint(Some(Rule::EvenOdd), true)?;
            }
            b"W" => self.clip = Some(Rule::NonZero),
            b"W*" => self.clip = Some(Rule::EvenOdd),

            b"g" | b"rg" | b"k" => self.device_color(operator, operands, false, resources),
            b"G" | b"RG" | b"K" => self.device_color(operator, operands, true, resources),
            b"cs" | b"CS" => {
                let is_stroke = operator == b"CS";
                let space = name.map(|name| self.color_space(name, resources)).unwrap_or_else(|| "DeviceGray".into());
                let space: Rc<str> = format!("/{space} {}", if is_stroke { "CS" } else { "cs" }).into();
                let (color, own) = self.paint_of(is_stroke);
                *own = space.clone();
                *color = Some(space);
            }
            b"sc" | b"scn" | b"SC" | b"SCN" => self.color(operands, operator[0] == b'S', resources),

            b"BT" => {
                self.state.text.matrix = Affine::IDENTITY;
                self.state.text.line = Affine::IDENTITY;
            }
            b"ET" => self.end_text(),
            b"Tc" => self.state.text.letter_space = number(0).unwrap_or(0.0),
            b"Tw" => self.state.text.word_space = number(0).unwrap_or(0.0),
            b"Tz" => self.state.text.scale = number(0).unwrap_or(100.0) / 100.0,
            b"TL" => self.state.text.leading = number(0).unwrap_or(0.0),
            b"Tr" => self.state.text.mode = number(0).unwrap_or(0.0) as i64,
            b"Ts" => self.state.text.rise = number(0).unwrap_or(0.0),
            b"Tf" => {
                if let [font, size] = operands {
                    let value = as_name(font).and_then(|name| resources.fonts.get_raw::<Object>(name));
                    self.state.text.size = as_number(size).unwrap_or(1.0);
                    self.state.text.font = Some(self.font(value?.into(), resources)?);
                }
            }
            b"Td" => {
                if let Some([x, y]) = numbers(operands) {
                    self.next_line(x, y);
                }
            }
            b"TD" => {
                if let Some([x, y]) = numbers(operands) {
                    self.state.text.leading = -y;
                    self.next_line(x, y);
                }
            }
            b"Tm" => {
                if let Some(matrix) = numbers(operands) {
                    self.state.text.matrix = Affine::new(matrix);
                    self.state.text.line = self.state.text.matrix;
                }
            }
            b"T*" => self.next_line(0.0, -self.state.text.leading),
            b"Tj" => self.show(operands)?,
            b"'" => {
                self.next_line(0.0, -self.state.text.leading);
                self.show(operands)?;
            }
            b"\"" => {
                if let [word_space, letter_space, text] = operands {
                    self.state.text.word_space = as_number(word_space).unwrap_or(0.0);
                    self.state.text.letter_space = as_number(letter_space).unwrap_or(0.0);
                    self.next_line(0.0, -self.state.text.leading);
                    self.show(&[text])?;
                }
            }
            b"TJ" => {
                if let Some(Object::Array(parts)) = operands.last() {
                    let parts: Vec<Object<'static>> = parts.iter::<Object>().collect();
                    self.show(&parts.iter().collect::<Vec<_>>())?;
                }
            }

            b"Do" => {
                if let Some(value) = name.and_then(|name| resources.x_objects.get_raw::<Object>(name)) {
                    let object = resources.x_objects.get::<Stream>(name?)?;
                    self.object(value.into(), &object, resources)?;
                }
            }
            b"BI" => {
                if let Some(Object::Stream(image)) = operands.last() {
                    self.inline_image(image, resources)?;
                }
            }
            b"sh" => {
                if let Some(shading) = name.and_then(|name| resources.shadings.get_raw::<Object>(name)) {
                    let name = self.content.registry.plain(Resource::Shading, &shading.into()).to_owned();
                    let mut body = b"q ".to_vec();
                    push_matrix(&mut body, self.state.matrix);
                    push(&mut body, format_args!("cm /{name} sh Q"));
                    self.add(Kind::Picture(body), self.state.clip, false, false)?;
                }
            }

            b"BMC" => self.mark(None),
            b"BDC" => {
                let layer = match operands {
                    [Object::Name(tag), properties] if &**tag == b"OC" => self.layer(properties, resources),
                    _ => None,
                };
                self.mark(layer);
            }
            b"EMC" => {
                self.marks.pop();
                self.off.pop();
            }
            _ => {}
        }
        Some(())
    }

    // Settings.

    fn dash(&mut self, dash: &Array<'static>, phase: f64) {
        let dash: Vec<f64> = dash.iter::<f64>().map(|length| length.max(0.0)).collect();
        // Dashes without any length would never get anywhere.
        let is_solid = dash.iter().sum::<f64>() <= 0.0;
        self.state.line.dash = Rc::new(if is_solid { Vec::new() } else { dash });
        self.state.line.phase = phase;
    }

    /// Handles the settings that `gs` changes together.
    fn settings(&mut self, settings: &Dict<'static>, resources: &Rc<Resources<'static>>) {
        let matrix = self.state.matrix;
        for (key, raw) in settings.entries() {
            let Some(value) = settings.get::<Object>(&*key) else { continue };
            let number = as_number(&value);
            let is_default = match &*key {
                b"Type" | b"FL" | b"SM" | b"RI" => continue,
                b"LW" => {
                    self.state.line.width = number.unwrap_or(1.0);
                    continue;
                }
                b"LC" => {
                    self.state.line.cap = number.unwrap_or(0.0) as i64;
                    continue;
                }
                b"LJ" => {
                    self.state.line.join = number.unwrap_or(0.0) as i64;
                    continue;
                }
                b"ML" => {
                    self.state.line.miter = number.unwrap_or(10.0);
                    continue;
                }
                b"D" => {
                    let mut parts = value.into_array().unwrap_or_default().flex_iter();
                    if let Some(dash) = parts.next::<Array>() {
                        self.dash(&dash, parts.next::<f64>().unwrap_or(0.0));
                    }
                    continue;
                }
                b"Font" => {
                    let Some(array) = value.into_array() else { continue };
                    let font = array.raw_iter().next().and_then(|font| self.font(font.into(), resources));
                    let size = array.iter::<Object>().nth(1).and_then(|size| as_number(&size));
                    if let (Some(font), Some(size)) = (font, size) {
                        self.state.text.font = Some(font);
                        self.state.text.size = size;
                    }
                    continue;
                }
                b"CA" | b"ca" => number == Some(1.0),
                b"BM" => as_name(&value).is_some_and(|name| matches!(&**name, b"Normal" | b"Compatible")),
                b"SMask" => as_name(&value).is_some(),
                b"OP" | b"op" | b"AIS" | b"SA" => matches!(value, Object::Boolean(false)),
                b"TK" => matches!(value, Object::Boolean(true)),
                b"OPM" => number == Some(0.0),
                _ => false,
            };
            let extra = Rc::make_mut(&mut self.state.extra);
            if is_default {
                extra.remove(&*key);
                continue;
            }
            let entry = match value {
                Object::Dict(mask) if &*key == b"SMask" => {
                    let place = format!("{:p} {:?}", mask.data(), matrix.as_coeffs()).into_bytes();
                    (place, Change::Mask(mask, matrix, resources.clone()))
                }
                value => {
                    let text = match &value {
                        Object::Number(number) => number.as_f64().to_string().into_bytes(),
                        Object::Boolean(value) => value.to_string().into_bytes(),
                        _ => identity(&raw.into()),
                    };
                    (text, Change::Value(Value::Direct(value)))
                }
            };
            extra.insert(key.to_vec(), entry);
        }
    }

    /// The colour for areas or lines, and the space that its numbers belong to.
    fn paint_of(&mut self, is_stroke: bool) -> (&mut Option<Rc<str>>, &mut Rc<str>) {
        if is_stroke {
            (&mut self.state.stroke, &mut self.state.stroke_space)
        } else {
            (&mut self.state.fill, &mut self.state.fill_space)
        }
    }

    fn device_color(
        &mut self,
        operator: &[u8],
        operands: &[&Object<'static>],
        is_stroke: bool,
        resources: &Rc<Resources<'static>>,
    ) {
        let (space, count) = match operator {
            b"g" | b"G" => ("DeviceGray", 1),
            b"rg" | b"RG" => ("DeviceRGB", 3),
            _ => ("DeviceCMYK", 4),
        };
        let components: Vec<f64> = operands.iter().filter_map(|operand| as_number(operand)).collect();
        if components.len() < count {
            return;
        }
        let mut text = Vec::new();
        for component in &components[components.len() - count..] {
            push_number(&mut text, *component);
            text.push(b' ');
        }
        let mut color = String::from_utf8_lossy(&text).into_owned();
        let own = self.color_space(&Name::new_unescaped(space.as_bytes()), resources);
        let space: Rc<str> = format!("/{own} {}", if is_stroke { "CS" } else { "cs" }).into();
        if own == space_name(operator) {
            color.push_str(std::str::from_utf8(operator).unwrap_or_default());
        } else {
            color = format!("{space} {color}{}", if is_stroke { "SCN" } else { "scn" });
        }
        let (paint, current) = self.paint_of(is_stroke);
        *paint = Some(color.into());
        *current = space;
    }

    fn color(&mut self, operands: &[&Object<'static>], is_stroke: bool, resources: &Rc<Resources<'static>>) {
        let mut text = Vec::new();
        for component in operands.iter().filter_map(|operand| as_number(operand)) {
            push_number(&mut text, component);
            text.push(b' ');
        }
        if let Some(name) = operands.last().and_then(|operand| as_name(operand)) {
            let Some(pattern) = self.pattern(name, resources) else {
                *self.paint_of(is_stroke).0 = None;
                return;
            };
            push(&mut text, format_args!("/{pattern} "));
        }
        let text = String::from_utf8_lossy(&text).into_owned();
        let (paint, space) = self.paint_of(is_stroke);
        *paint = Some(format!("{space} {text}{}", if is_stroke { "SCN" } else { "scn" }).into());
    }

    /// The name of a colour space. Files can say that the simple ones mean something more exact.
    fn color_space(&mut self, name: &Name<'static>, resources: &Rc<Resources<'static>>) -> String {
        let default = match &**name {
            b"DeviceGray" | b"G" => "DefaultGray",
            b"DeviceRGB" | b"RGB" => "DefaultRGB",
            b"DeviceCMYK" | b"CMYK" => "DefaultCMYK",
            b"Pattern" => return "Pattern".into(),
            _ => "",
        };
        let raw = if default.is_empty() {
            resources.color_spaces.get_raw::<Object>(name)
        } else {
            resources.color_spaces.get_raw::<Object>(default.as_bytes())
        };
        match raw {
            Some(space) => self.content.registry.plain(Resource::ColorSpace, &space.into()).to_owned(),
            None => match default {
                "DefaultRGB" => "DeviceRGB".into(),
                "DefaultCMYK" => "DeviceCMYK".into(),
                _ => "DeviceGray".into(),
            },
        }
    }

    fn pattern(&mut self, name: &Name<'static>, resources: &Rc<Resources<'static>>) -> Option<String> {
        let value: Value = resources.patterns.get_raw::<Object>(name)?.into();
        let pattern = resources.get_pattern(name)?;
        let origin = self.origin;
        let key = [identity(&value), format!("{:?}", origin.as_coeffs()).into_bytes()].concat();
        let name = self.content.registry.name(Resource::Pattern, key, || match &pattern {
            Object::Stream(stream) => {
                let changes = moved(stream, origin, resources);
                if changes.is_empty() { Recipe::Plain(value) } else { Recipe::Changed(pattern, changes) }
            }
            Object::Dict(dict) if origin != Affine::IDENTITY => {
                let matrix = Change::Matrix(origin * matrix_of(dict));
                Recipe::Changed(pattern, vec![(b"Matrix", matrix)])
            }
            _ => Recipe::Plain(value),
        });
        Some(name.to_owned())
    }

    /// The number of a font in `Content::fonts`.
    fn font(&mut self, value: Value, resources: &Rc<Resources<'static>>) -> Option<usize> {
        let key = identity(&value);
        if let Some(font) = self.fonts.get(&key) {
            return *font;
        }
        let dict = match &value {
            Value::Ref(id) => self.document.pdf.xref().get::<Dict>(*id),
            Value::Direct(object) => object.clone().into_dict(),
        };
        let font = dict.and_then(|dict| Some((self.document.font(&dict)?, dict)));
        let index = font.map(|(font, dict)| {
            let without_resources =
                dict.get::<Name>(b"Subtype").as_deref() == Some(b"Type3") && !dict.contains_key(b"Resources");
            self.content.registry.name(Resource::Font, key.clone(), || {
                if without_resources {
                    let changes = vec![(&b"Resources"[..], Change::Resources(resources.clone()))];
                    Recipe::Changed(Object::Dict(dict.clone()), changes)
                } else {
                    Recipe::Plain(value)
                }
            });
            self.content.fonts.push(UsedFont { dict, font, glyphs: HashMap::new(), codes: None });
            self.content.fonts.len() - 1
        });
        self.fonts.insert(key, index);
        index
    }

    // Layers.

    fn mark(&mut self, layer: Option<(String, bool)>) {
        self.off.push(layer.as_ref().is_some_and(|(_, is_on)| !is_on));
        self.marks.push(layer.map(|(name, _)| name));
    }

    /// The name of a layer, and whether it's on.
    fn layer(&mut self, properties: &Object<'static>, resources: &Rc<Resources<'static>>) -> Option<(String, bool)> {
        let name = as_name(properties)?;
        let value = resources.properties.get_raw::<Object>(name)?;
        let dict = resources.properties.get::<Dict>(name)?;
        self.known_layer(value.into(), &dict)
    }

    fn known_layer(&mut self, value: Value, dict: &Dict<'static>) -> Option<(String, bool)> {
        let id = match &value {
            Value::Ref(id) => Some(*id),
            Value::Direct(_) => None,
        };
        let is_on = self.document.is_on(dict, id);
        Some((self.content.registry.plain(Resource::Layer, &value).to_owned(), is_on))
    }

    // Paths.

    fn paint(&mut self, fill: Option<Rule>, stroke: bool) -> Option<()> {
        let path = std::mem::take(&mut self.pen.path);
        let clip = self.clip.take();
        if path.elements().is_empty() {
            return Some(());
        }
        let matrix = self.state.matrix;
        let on_page = matrix * &path;
        let fill = fill.filter(|_| self.state.fill.is_some());
        let stroke = stroke && self.state.stroke.is_some();
        if fill.is_some() || stroke {
            let mut width = None;
            let mut own = None;
            let mut scale = 1.0;
            if stroke {
                let mean = matrix.determinant().abs().sqrt();
                match uniform_scale(matrix) {
                    Some(uniform) => scale = uniform,
                    None => {
                        // Such lines are wider in one direction, so they are drawn in their own space.
                        let mut body = b"q ".to_vec();
                        push_matrix(&mut body, matrix);
                        body.extend_from_slice(b"cm ");
                        push_path(&mut body, &path);
                        body.extend_from_slice(paint_operator(fill, true));
                        body.extend_from_slice(b" Q");
                        own = Some(body);
                    }
                }
                width = Some(self.state.line.width * mean);
            }
            let around = width.unwrap_or(0.0) / 2.0;
            let is_simple = own.is_none() && self.state.extra.is_empty();
            let parts = is_simple.then(|| separate(&on_page, fill.is_some(), width)).flatten();
            for path in parts.unwrap_or_else(|| vec![on_page.clone()]) {
                let bounds = path.bounding_box().inflate(around, around);
                let kind = Kind::Path(Path { path, fill, stroke: width, own: own.take() });
                self.add_scaled(kind, bounds, fill.is_some(), stroke.then_some(scale))?;
            }
        }
        if let Some(rule) = clip {
            self.cut(&on_page, rule);
        }
        Some(())
    }

    /// Everything from here on only shows inside the path.
    fn cut(&mut self, path: &BezPath, rule: Rule) {
        let bounds = path.bounding_box();
        self.state.clip = intersect(self.state.clip, bounds);
        if as_rect(path).is_none() {
            let clips = Rc::make_mut(&mut self.state.clips);
            push_path(clips, path);
            clips.extend_from_slice(if rule == Rule::EvenOdd { b" W* n " } else { b" W n " });
        }
    }

    // Text.

    fn next_line(&mut self, x: f64, y: f64) {
        let text = &mut self.state.text;
        text.line *= Affine::translate((x, y));
        text.matrix = text.line;
    }

    fn show(&mut self, parts: &[&Object<'static>]) -> Option<()> {
        // Without a font, the text can't be read, and nothing is known about how far it goes.
        let font_index = self.state.text.font?;
        let text = self.state.text.clone();
        let is_horizontal = self.content.fonts[font_index].font.is_horizontal();
        let page = self.state.matrix;
        let mut word: Option<Word> = None;
        let mut bounds: Option<Rect> = None;
        let mut run: Vec<u8> = Vec::new();
        // The distance since the last letter, in thousandths of an em.
        let mut distance = 0.0;
        let mut after_space = false;
        let mut is_first = true;
        let start = self.content.letters.len();
        self.content.letters.reserve(16);
        for part in parts {
            let bytes = match part {
                Object::Number(number) => {
                    let number = number.as_f64();
                    distance += number;
                    let length = -number / 1000.0 * text.size;
                    let step = if is_horizontal { (length * text.scale, 0.0) } else { (0.0, length) };
                    self.state.text.matrix *= Affine::translate(step);
                    continue;
                }
                Object::String(string) => string.as_bytes(),
                _ => continue,
            };
            let mut offset = 0;
            while offset < bytes.len() {
                let code = self.content.fonts[font_index].font.read_code(bytes, offset);
                let end = (offset + usize::from(code.len).max(1)).min(bytes.len());
                let glyph = self.content.fonts[font_index].glyph(code);
                let matrix = page * self.state.text.matrix;
                let em = matrix * Affine::new([text.size * text.scale, 0.0, 0.0, text.size, 0.0, text.rise]);
                let origin = em * (Point::ZERO - glyph.displacement / 1000.0);

                let is_space = glyph.text.chars().all(char::is_whitespace);
                let is_gap = !(-300.0..=170.0).contains(&-distance);
                if word.is_none() || is_gap || (after_space && !is_space) {
                    if let Some(word) = word.take() {
                        self.finish_word(word, &mut run, bounds.take())?;
                    }
                    let [a, b, c, d, ..] = em.as_coeffs();
                    let is_upright = is_horizontal && a > 0.0 && d > 0.0 && b.abs() < a * 1e-3;
                    let size = if is_upright { d } else { c.hypot(d) };
                    let outline = match text.mode {
                        1 | 2 | 5 | 6 => self.state.line.width * page.determinant().abs().sqrt() / size,
                        _ => 0.0,
                    };
                    word = Some(Word {
                        letters: self.content.letters.len()..0,
                        font: font_index,
                        size,
                        stretch: if is_upright { a / d } else { 1.0 },
                        slant: if is_upright { c / d } else { 0.0 },
                        is_upright,
                        outline,
                        matrix,
                        codes: Vec::new(),
                        follows: (!is_first).then_some(distance),
                    });
                } else if distance != 0.0 {
                    let codes = &mut word.as_mut()?.codes;
                    push_string(codes, &run);
                    run.clear();
                    push_number(codes, distance);
                }
                is_first = false;
                distance = 0.0;
                after_space = is_space;
                run.extend_from_slice(&bytes[offset..end]);

                let advance = glyph.advance / 1000.0;
                let across = em * Point::new(advance.x, 0.0) - em * Point::ZERO;
                self.content.letters.push(Letter {
                    text: glyph.text.clone(),
                    code,
                    x: origin.x,
                    y: origin.y,
                    advance: if is_horizontal { across.hypot() } else { 0.0 },
                });
                if glyph.bounds.area() > 0.0 {
                    let moved = Affine::translate(origin - em * Point::ZERO) * em * Affine::scale(0.001);
                    let inked = moved.transform_rect_bbox(glyph.bounds);
                    bounds = Some(bounds.map_or(inked, |bounds| bounds.union(inked)));
                }

                let extra =
                    text.letter_space + if code == (CharCode { value: 32, len: 1 }) { text.word_space } else { 0.0 };
                let step = if is_horizontal {
                    ((advance.x * text.size + extra) * text.scale, 0.0)
                } else {
                    (0.0, advance.y * text.size + extra)
                };
                self.state.text.matrix *= Affine::translate(step);
                offset = end;
            }
        }
        if let Some(word) = word {
            self.finish_word(word, &mut run, bounds)?;
        }
        debug_assert!(self.content.letters.len() >= start);
        Some(())
    }

    fn finish_word(&mut self, mut word: Word, run: &mut Vec<u8>, bounds: Option<Rect>) -> Option<()> {
        push_string(&mut word.codes, run);
        run.clear();
        word.letters.end = self.content.letters.len();
        let mode = self.state.text.mode;
        let at = Point::new(word.matrix.as_coeffs()[4], word.matrix.as_coeffs()[5]);
        let mut bounds = bounds.unwrap_or(Rect::from_points(at, at));
        let around = word.outline * word.size / 2.0;
        if around > 0.0 && bounds.area() > 0.0 {
            bounds = bounds.inflate(around, around);
        }
        if mode >= 4 {
            // The letters cut off what comes after them.
            let text = self.text_setup(7);
            push(&mut self.text_clip, format_args!("{} ", String::from_utf8_lossy(&text)));
            push_matrix(&mut self.text_clip, word.matrix);
            self.text_clip.extend_from_slice(b"Tm [");
            self.text_clip.extend_from_slice(&word.codes);
            self.text_clip.extend_from_slice(b"] TJ ");
            self.text_clip_bounds = Some(self.text_clip_bounds.map_or(bounds, |all| all.union(bounds)));
        }
        let (fills, strokes) = match mode {
            1 | 5 => (false, true),
            2 | 6 => (true, true),
            3 | 7 => (false, false),
            _ => (true, false),
        };
        if mode == 7 || (fills && self.state.fill.is_none()) || (strokes && self.state.stroke.is_none()) {
            return Some(());
        }
        let scale = self.state.matrix.determinant().abs().sqrt();
        self.add_scaled(Kind::Word(word), bounds, fills, strokes.then_some(scale))
    }

    fn text_setup(&self, mode: i64) -> Vec<u8> {
        let text = &self.state.text;
        let mut out = format!("/F{} ", text.font.unwrap_or(0)).into_bytes();
        push_number(&mut out, text.size);
        out.extend_from_slice(b" Tf");
        for (value, default, operator) in [
            (text.letter_space, 0.0, "Tc"),
            (text.word_space, 0.0, "Tw"),
            (text.scale * 100.0, 100.0, "Tz"),
            (text.rise, 0.0, "Ts"),
            (mode as f64, 0.0, "Tr"),
        ] {
            if value != default {
                out.push(b' ');
                push_number(&mut out, value);
                push(&mut out, format_args!(" {operator}"));
            }
        }
        out
    }

    fn end_text(&mut self) {
        if let Some(bounds) = self.text_clip_bounds.take() {
            let letters = std::mem::take(&mut self.text_clip);
            self.state.clip = intersect(self.state.clip, bounds);
            let clips = Rc::make_mut(&mut self.state.clips);
            clips.extend_from_slice(b"BT ");
            clips.extend_from_slice(&letters);
            clips.extend_from_slice(b"ET 0 Tr 0 Tc 0 Tw 100 Tz 0 Ts ");
        }
    }

    // Images and forms.

    fn object(&mut self, value: Value, object: &Stream<'static>, resources: &Rc<Resources<'static>>) -> Option<()> {
        let dict = object.dict();
        let marks = self.marks.len();
        if let Some(raw) = dict.get_raw::<Object>(b"OC")
            && let Some(layer) = dict.get::<Dict>(b"OC")
        {
            let layer = self.known_layer(raw.into(), &layer);
            self.mark(layer);
        }
        match dict.get::<Name>(b"Subtype").as_deref() {
            Some(b"Image") => {
                let is_mask = dict.get::<bool>(b"ImageMask").unwrap_or(false);
                let own = dict.get::<Name>(b"ColorSpace").and_then(|space| self.default_space(&space, resources));
                let key = [&*identity(&value), own.as_ref().map_or(&b""[..], |_| b" d")].concat();
                let name = self.content.registry.name(Resource::Object, key, || match own {
                    Some(space) => {
                        let changes = vec![(&b"ColorSpace"[..], Change::Value(space))];
                        Recipe::Changed(Object::Stream(object.clone()), changes)
                    }
                    None => Recipe::Plain(value),
                });
                let name = name.to_owned();
                self.image(&name, is_mask)?;
            }
            Some(b"PS") => {}
            _ => self.form(value, object, resources)?,
        }
        self.marks.truncate(marks);
        self.off.truncate(marks);
        Some(())
    }

    /// The exact colours that a file wants for images with a simple colour space.
    fn default_space(&self, space: &Name<'static>, resources: &Rc<Resources<'static>>) -> Option<Value> {
        let default: &[u8] = match &**space {
            b"DeviceGray" | b"G" => b"DefaultGray",
            b"DeviceRGB" | b"RGB" => b"DefaultRGB",
            b"DeviceCMYK" | b"CMYK" => b"DefaultCMYK",
            _ => return None,
        };
        resources.color_spaces.get_raw::<Object>(default).map(Into::into)
    }

    fn inline_image(&mut self, image: &Stream<'static>, resources: &Rc<Resources<'static>>) -> Option<()> {
        let dict = image.dict();
        let is_mask = dict.get::<bool>(b"IM").or(dict.get(b"ImageMask")).unwrap_or(false);
        let space = dict.get::<Name>(b"CS").or(dict.get(b"ColorSpace")).and_then(|name| {
            let own = resources.color_spaces.get_raw::<Object>(&name).map(Into::into);
            own.or_else(|| self.default_space(&name, resources))
        });
        let key = format!("{:p}", dict.data()).into_bytes();
        let recipe = || Recipe::Inline(image.clone(), space);
        let name = self.content.registry.name(Resource::Object, key, recipe).to_owned();
        self.image(&name, is_mask)
    }

    fn image(&mut self, name: &str, is_mask: bool) -> Option<()> {
        let mut body = b"q ".to_vec();
        push_matrix(&mut body, self.state.matrix);
        push(&mut body, format_args!("cm /{name} Do Q"));
        let bounds = self.state.matrix.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0));
        if is_mask && self.state.fill.is_none() {
            return Some(());
        }
        self.add(Kind::Picture(body), bounds, is_mask, false)
    }

    fn form(&mut self, value: Value, form: &Stream<'static>, resources: &Rc<Resources<'static>>) -> Option<()> {
        let id = form.obj_id();
        // In damaged files, forms can contain themselves.
        let is_inside = id.obj_number > 0 && self.inside.contains(&id);
        if is_inside || self.inside.len() >= MAX_DEPTH {
            return Some(());
        }
        let dict = form.dict();
        let own = dict.get::<Dict>(b"Resources").map(|dict| Rc::new(Resources::new(dict)));
        let inner = own.as_ref().unwrap_or(resources).clone();
        let matrix = self.state.matrix * matrix_of(dict);
        let frame = dict
            .get::<[f64; 4]>(b"BBox")
            .map(|[x0, y0, x1, y1]| matrix * Rect::from_points((x0, y0), (x1, y1)).to_path(0.1));

        // What's inside a group is put together first, and then blended with what's below as a whole.
        let group = dict.get::<Dict>(b"Group");
        let is_blended = [&b"CA"[..], b"ca", b"BM", b"SMask"].iter().any(|key| self.state.extra.contains_key(*key));
        let is_group = group.as_ref().is_some_and(|group| {
            is_blended || group.get::<bool>(b"K").unwrap_or(false) || blends(&inner, &mut Vec::new())
        });
        let content = self.document.form(form)?;
        let is_drawing = content.len() > 3000 && !has_text(&inner, &mut Vec::new());
        if is_group || is_drawing {
            let key = [&identity(&value)[..], b" f"].concat();
            let changes = moved(form, Affine::IDENTITY, resources);
            let name = self.content.registry.name(Resource::Object, key, || {
                if changes.is_empty() {
                    Recipe::Plain(value)
                } else {
                    Recipe::Changed(Object::Stream(form.clone()), changes)
                }
            });
            let mut body = b"q ".to_vec();
            let name = name.to_owned();
            push_matrix(&mut body, self.state.matrix);
            push(&mut body, format_args!("cm /{name} Do Q"));
            let bounds = frame.map_or(self.state.clip, |frame| frame.bounding_box());
            return self.add(Kind::Picture(body), bounds, self.state.fill.is_some(), self.state.stroke.is_some());
        }

        let before = self.state.clone();
        let origin = std::mem::replace(&mut self.origin, matrix);
        self.state.matrix = matrix;
        if let Some(frame) = frame {
            self.cut(&frame, Rule::NonZero);
        }
        self.inside.push(id);
        self.run(content, &inner)?;
        self.inside.pop();
        self.origin = origin;
        self.state = before;
        Some(())
    }

    /// Notes, form fields and so on are drawn on top of the page.
    fn annotation(&mut self, annotation: &Dict<'static>, resources: &Rc<Resources<'static>>) -> Option<()> {
        let flags = annotation.get::<u32>(b"F").unwrap_or(0);
        let (hidden, not_on_screen) = (1 << 1, 1 << 5);
        let kind = annotation.get::<Name>(b"Subtype");
        if flags & (hidden | not_on_screen) != 0 || kind.as_deref() == Some(b"Popup") {
            return Some(());
        }
        let picture = appearance(annotation);
        if kind.as_deref() == Some(b"Widget")
            && let Some(look) = fields::look(self.document, annotation, picture.is_some())
        {
            let font = self.font_for(&look);
            if font.is_some() || picture.is_none() {
                return self.field(&look, font);
            }
        }
        let Some((value, look)) = picture else {
            return self.mark_text(annotation, kind.as_deref().unwrap_or_default());
        };
        let (Some([x0, y0, x1, y1]), Some([a, b, c, d])) =
            (annotation.get::<[f64; 4]>(b"Rect"), look.dict().get::<[f64; 4]>(b"BBox"))
        else {
            return Some(());
        };
        let place = Rect::from_points((x0, y0), (x1, y1));
        let shape = matrix_of(look.dict()).transform_rect_bbox(Rect::from_points((a, b), (c, d)));
        if shape.width() <= 0.0 || shape.height() <= 0.0 {
            return Some(());
        }
        let (across, up) = (place.width() / shape.width(), place.height() / shape.height());
        self.state.matrix *=
            Affine::new([across, 0.0, 0.0, up, place.x0 - across * shape.x0, place.y0 - up * shape.y0]);
        self.object(value, &look, resources)
    }

    /// The font for the text of a field, unless some letters aren't in any.
    fn font_for(&mut self, look: &Look) -> Option<usize> {
        let nothing = Rc::new(Resources::new(Dict::empty()));
        let letters = look.letters();
        let fonts = [look.font.clone(), usual_font()];
        fonts.into_iter().flatten().find_map(|font| {
            let index = self.font(font, &nothing)?;
            let font = &mut self.content.fonts[index];
            letters.iter().all(|letter| font.written(*letter).is_some()).then_some(index)
        })
    }

    /// Draws a field that has no picture of what is in it.
    fn field(&mut self, look: &Look, font: Option<usize>) -> Option<()> {
        let nothing = Rc::new(Resources::new(Dict::empty()));
        self.state.matrix *= look.matrix;
        self.run(Vec::leak(look.frame.clone()), &nothing)?;
        if look.text.is_empty() {
            return Some(());
        }
        let Some(index) = font.or_else(|| self.font(usual_font()?, &nothing)) else { return Some(()) };
        let font = &mut self.content.fonts[index];
        let written: HashMap<char, Written> =
            look.letters().into_iter().filter_map(|letter| Some((letter, font.written(letter)?))).collect();
        let (size, text) = look.write(&font.dict, &|letter| written.get(&letter).copied());
        self.run(Vec::leak(look.color.clone()), &nothing)?;
        self.state.text.font = Some(index);
        self.state.text.size = size;
        self.run(Vec::leak(text), &nothing)
    }

    /// Draws highlights and lines that say which text they belong to, but not what they look like.
    fn mark_text(&mut self, annotation: &Dict<'static>, kind: &[u8]) -> Option<()> {
        let is_highlight = kind == b"Highlight";
        if !is_highlight && !matches!(kind, b"Underline" | b"StrikeOut" | b"Squiggly") {
            return Some(());
        }
        let color: Vec<f64> = annotation.get::<Array>(b"C").unwrap_or_default().iter::<f64>().collect();
        let color = match color[..] {
            [gray] => format!("{gray} g {gray} G"),
            [r, g, b] => format!("{r} {g} {b} rg {r} {g} {b} RG"),
            [c, m, y, k] => format!("{c} {m} {y} {k} k {c} {m} {y} {k} K"),
            _ => return Some(()),
        };
        self.run(Vec::leak(color.into_bytes()), &Rc::new(Resources::new(Dict::empty())))?;
        let mut settings = BTreeMap::new();
        if is_highlight {
            let blend = Object::Name(Name::new_unescaped(b"Multiply"));
            settings.insert(b"BM".to_vec(), (b"/Multiply".to_vec(), Change::Value(Value::Direct(blend))));
        }
        self.state.extra = Rc::new(settings);
        let places: Vec<f64> = annotation.get::<Array>(b"QuadPoints").unwrap_or_default().iter::<f64>().collect();
        for place in places.chunks_exact(8) {
            // The corners at the top left, top right, bottom left and bottom right.
            let [a, b, c, d] = [0, 2, 4, 6].map(|i| Point::new(place[i], place[i + 1]));
            if is_highlight {
                self.pen.path.move_to(a);
                self.pen.path.line_to(b);
                self.pen.path.line_to(d);
                self.pen.path.line_to(c);
                self.pen.path.close_path();
                self.paint(Some(Rule::NonZero), false)?;
            } else {
                let height = (a - c).hypot();
                let up = if kind == b"StrikeOut" { 0.4 } else { 0.1 };
                self.state.line.width = height * 0.06;
                self.pen.path.move_to(c.lerp(a, up));
                self.pen.path.line_to(d.lerp(b, up));
                self.paint(None, true)?;
            }
        }
        Some(())
    }

    // Atoms.

    fn add(&mut self, kind: Kind, bounds: Rect, fills: bool, strokes: bool) -> Option<()> {
        self.add_scaled(kind, bounds, fills, strokes.then_some(1.0))
    }

    /// Adds an atom. `stroke` says how much wider lines get on the page.
    fn add_scaled(&mut self, kind: Kind, bounds: Rect, fills: bool, stroke: Option<f64>) -> Option<()> {
        let shown = intersect(bounds, self.state.clip);
        if shown.width() < 0.0 || shown.height() < 0.0 {
            return Some(());
        }
        if self.content.atoms.len() >= MAX_ATOMS {
            return None;
        }
        let is_cut = shown != bounds;
        let base = self.base(is_cut)?;
        let fill = fills.then(|| self.state.fill.clone()).flatten().map(|fill| self.known(fill.as_bytes().to_vec()));
        let stroke = stroke.and_then(|scale| {
            let color = self.state.stroke.clone()?;
            let line = self.state.line.setup(scale, &color);
            Some(self.known(line))
        });
        let is_word = matches!(kind, Kind::Word(_));
        let text = is_word.then(|| self.known(self.text_setup(self.state.text.mode)));
        let is_cut_off = shown.area() < SEEN * bounds.area();
        let is_invisible = is_word && (self.state.text.mode == 3 || is_cut_off);
        let hidden = is_invisible || self.off.contains(&true);
        let opacity =
            self.state.extra.get(&b"ca"[..]).and_then(|(text, _)| std::str::from_utf8(text).ok()?.parse().ok());
        let setup = Setup { base, fill, stroke, text };
        self.content.atoms.push(Atom { kind, bounds: shown, hidden, opacity: opacity.unwrap_or(1.0), setup });
        Some(())
    }

    fn known(&mut self, text: Vec<u8>) -> usize {
        let texts = &mut self.content.texts;
        *self.known.entry(text).or_insert_with_key(|text| {
            texts.push(text.clone());
            texts.len() - 1
        })
    }

    /// Layers, what is cut off, and transparency.
    fn base(&mut self, is_cut: bool) -> Option<usize> {
        let mut out = Vec::new();
        for name in self.marks.iter().flatten() {
            push(&mut out, format_args!("/OC /{name} BDC "));
        }
        out.extend_from_slice(b"q ");
        out.extend_from_slice(&self.state.clips);
        if is_cut {
            let clip = self.state.clip;
            for value in [clip.x0, clip.y0, clip.width().max(0.0), clip.height().max(0.0)] {
                push_points(&mut out, value);
                out.push(b' ');
            }
            out.extend_from_slice(b"re W n ");
        }
        if !self.state.extra.is_empty() {
            let mut key = Vec::new();
            for (name, (text, _)) in self.state.extra.iter() {
                key.extend_from_slice(name);
                key.push(b' ');
                key.extend_from_slice(text);
                key.push(b';');
            }
            let extra = self.state.extra.clone();
            let name = self.content.registry.name(Resource::State, key, || {
                Recipe::State(extra.iter().map(|(name, (_, setting))| (name.clone(), setting.clone())).collect())
            });
            push(&mut out, format_args!("/{name} gs "));
        }
        self.settings += out.len() as u64;
        (self.settings <= MAX_SETTINGS).then(|| self.known(out))
    }
}

impl Line {
    fn setup(&self, scale: f64, color: &str) -> Vec<u8> {
        let mut out = Vec::new();
        push_number(&mut out, self.width * scale);
        push(&mut out, format_args!(" w {} J {} j ", self.cap.clamp(0, 2), self.join.clamp(0, 2)));
        push_number(&mut out, self.miter.max(1.0));
        out.extend_from_slice(b" M [");
        for (i, length) in self.dash.iter().enumerate() {
            if i > 0 {
                out.push(b' ');
            }
            push_number(&mut out, length * scale);
        }
        out.extend_from_slice(b"] ");
        push_number(&mut out, self.phase * scale);
        push(&mut out, format_args!(" d {color}"));
        out
    }
}

impl UsedFont {
    /// How the font writes a letter, if it has it.
    fn written(&mut self, letter: char) -> Option<Written> {
        if self.codes.is_none() {
            let is_composite = self.dict.get::<Name>(b"Subtype").as_deref() == Some(b"Type0");
            let (count, len) = if is_composite { (1 << 16, 2) } else { (1 << 8, 1) };
            let mut codes = HashMap::new();
            for code in (0..count).map(|value| CharCode { value, len }) {
                if let FontGlyph::Outline(glyph) = self.font.glyph(self.font.map_code(code), code)
                    && let Some(BfString::Char(letter)) = glyph.as_unicode()
                {
                    codes.entry(letter).or_insert(code);
                }
            }
            self.codes = Some(codes);
        }
        let code = *self.codes.as_ref()?.get(&letter)?;
        let glyph = self.glyph(code);
        let is_there = letter.is_whitespace() || glyph.bounds.area() > 0.0;
        is_there.then_some((code, glyph.advance.x))
    }

    fn glyph(&mut self, code: CharCode) -> Rc<Glyph> {
        let font = &self.font;
        let glyph = self.glyphs.entry((code.value, code.len)).or_insert_with(|| {
            let id = font.map_code(code);
            let (text, bounds) = match font.glyph(id, code) {
                FontGlyph::Outline(glyph) if glyph.font_data().is_some_and(|font| is_blank(&font.data)) => {
                    let text = glyph.as_unicode();
                    let is_visible = !matches!(text, None | Some(BfString::Char(' ' | '\u{3000}')));
                    let usual = Rect::new(0.0, -120.0, font.code_advance(code).x.max(500.0), 880.0);
                    (text, if is_visible { usual } else { Rect::ZERO })
                }
                FontGlyph::Outline(glyph) => {
                    let stretch = Affine::scale_non_uniform(font.glyph_stretch(id, code), 1.0);
                    (glyph.as_unicode(), (stretch * glyph.outline()).bounding_box())
                }
                FontGlyph::Type3(glyph) => {
                    let matrix = Affine::scale(1000.0) * glyph.font().matrix();
                    let width = glyph.advance_width();
                    let whole = matrix.transform_rect_bbox(Rect::new(0.0, 0.0, 1000.0, 1000.0));
                    let bounds = if glyph.program().is_some() {
                        Rect::new(0.0, -250.0, f64::from(width), whole.y1.clamp(750.0, 1000.0))
                    } else {
                        Rect::ZERO
                    };
                    (glyph.as_unicode(), bounds)
                }
            };
            let text = match text {
                Some(BfString::Char(char)) => char.to_string(),
                Some(BfString::String(text)) if !text.is_empty() => text,
                _ => '\u{FFFD}'.to_string(),
            };
            Rc::new(Glyph {
                text: text.into(),
                advance: font.code_advance(code),
                displacement: font.origin_displacement(code),
                bounds,
            })
        });
        glyph.clone()
    }
}

impl Content {
    /// The text of an atom, or nothing if it isn't a word.
    pub fn text(&self, atom: &Atom) -> String {
        match &atom.kind {
            Kind::Word(word) => self.letters[word.letters.clone()].iter().map(|letter| &*letter.text).collect(),
            _ => String::new(),
        }
    }

    /// Which instructions set the colour of an atom's areas and letters, or of its lines if it only has those. The other
    /// value says whether it's the colour of lines.
    pub fn color_of(&self, atom: &Atom) -> Option<(usize, bool)> {
        atom.setup.fill.map(|fill| (fill, false)).or(atom.setup.stroke.map(|stroke| (stroke, true)))
    }

    pub fn instructions(&self, number: usize) -> &[u8] {
        &self.texts[number]
    }

    /// Writes some of the atoms, which have to be in the order of the page, as instructions that work on their own.
    pub fn join(&self, atoms: &[usize]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut current: Option<Setup> = None;
        let mut before = usize::MAX;
        // Whether text and an array of letters have been started.
        let (mut in_text, mut in_array) = (false, false);
        for &index in atoms {
            let Atom { kind, setup, .. } = &self.atoms[index];
            // Settings of text that aren't always given would go on to the next text.
            let has_leftover = |setup: Setup| setup.text.is_some_and(|text| !self.texts[text].ends_with(b"Tf"));
            let fits = current.is_some_and(|now| {
                now.base == setup.base && (setup.text.is_none() || now.text == setup.text || !has_leftover(now))
            });
            let is_word = matches!(kind, Kind::Word(_));
            let is_same = |now: Option<usize>, wanted: Option<usize>| wanted.is_none() || now == wanted;
            let is_ready = fits
                && current.is_some_and(|now| {
                    is_same(now.fill, setup.fill) && is_same(now.stroke, setup.stroke) && is_same(now.text, setup.text)
                });
            if in_array && (!is_ready || before + 1 != index || !follows(kind)) {
                out.extend_from_slice(b"] TJ\n");
                in_array = false;
            }
            if in_text && (!is_word || !fits) {
                out.extend_from_slice(b"ET\n");
                in_text = false;
            }
            if !fits {
                self.close(&mut out, current);
                out.extend_from_slice(&self.texts[setup.base]);
                current = Some(Setup { base: setup.base, fill: None, stroke: None, text: None });
            }
            let now = current.as_mut().expect("it was just set");
            if is_word && !in_text {
                out.extend_from_slice(b"BT\n");
                in_text = true;
            }
            for (now, wanted) in
                [(&mut now.fill, setup.fill), (&mut now.stroke, setup.stroke), (&mut now.text, setup.text)]
            {
                if let Some(wanted) = wanted.filter(|wanted| *now != Some(*wanted)) {
                    out.extend_from_slice(&self.texts[wanted]);
                    out.push(b'\n');
                    *now = Some(wanted);
                }
            }
            match kind {
                Kind::Word(word) => {
                    if in_array {
                        push_number(&mut out, word.follows.unwrap_or(0.0));
                    } else {
                        push_matrix(&mut out, word.matrix);
                        out.extend_from_slice(b"Tm [");
                        in_array = true;
                    }
                    out.extend_from_slice(&word.codes);
                }
                Kind::Path(path) => {
                    match &path.own {
                        Some(own) => out.extend_from_slice(own),
                        None => {
                            push_path(&mut out, &path.path);
                            out.extend_from_slice(paint_operator(path.fill, path.stroke.is_some()));
                        }
                    }
                    out.push(b'\n');
                }
                Kind::Picture(body) => {
                    out.extend_from_slice(body);
                    out.push(b'\n');
                }
            }
            before = index;
        }
        if in_array {
            out.extend_from_slice(b"] TJ\n");
        }
        if in_text {
            out.extend_from_slice(b"ET\n");
        }
        self.close(&mut out, current);
        out
    }

    fn close(&self, out: &mut Vec<u8>, setup: Option<Setup>) {
        if let Some(setup) = setup {
            out.push(b'Q');
            let base = &self.texts[setup.base];
            for _ in base.windows(5).filter(|window| window == b" BDC ") {
                out.extend_from_slice(b" EMC");
            }
            out.push(b'\n');
        }
    }
}

fn follows(kind: &Kind) -> bool {
    matches!(kind, Kind::Word(Word { follows: Some(_), .. }))
}

fn space_name(operator: &[u8]) -> &'static str {
    match operator {
        b"g" | b"G" => "DeviceGray",
        b"rg" | b"RG" => "DeviceRGB",
        _ => "DeviceCMYK",
    }
}

fn paint_operator(fill: Option<Rule>, stroke: bool) -> &'static [u8] {
    match (fill, stroke) {
        (Some(Rule::NonZero), false) => b"f",
        (Some(Rule::EvenOdd), false) => b"f*",
        (Some(Rule::NonZero), true) => b"B",
        (Some(Rule::EvenOdd), true) => b"B*",
        (None, true) => b"S",
        (None, false) => b"n",
    }
}

/// How much longer things get, if that's the same in all directions.
pub fn uniform_scale(matrix: Affine) -> Option<f64> {
    let [a, b, c, d, ..] = matrix.as_coeffs();
    let (first, second) = (a.hypot(b), c.hypot(d));
    let is_even = (first - second).abs() <= 1e-3 * first.max(second);
    let is_square = (a * c + b * d).abs() <= 1e-3 * first * second;
    (is_even && is_square).then_some(first)
}

/// Rectangles that don't overlap have an intersection with a negative size.
fn intersect(a: Rect, b: Rect) -> Rect {
    Rect { x0: a.x0.max(b.x0), y0: a.y0.max(b.y0), x1: a.x1.min(b.x1), y1: a.y1.min(b.y1) }
}

/// The rectangle that a path is, if it's just one and isn't turned.
pub fn as_rect(path: &BezPath) -> Option<Rect> {
    rects(path).filter(|rects| rects.len() == 1).map(|rects| rects[0])
}

/// The rectangles that a path consists of, if there's nothing else in it.
pub fn rects(path: &BezPath) -> Option<Vec<Rect>> {
    let mut rects = Vec::new();
    let mut corners: Vec<Point> = Vec::new();
    let finish = |corners: &mut Vec<Point>, rects: &mut Vec<Rect>| -> Option<()> {
        if corners.len() == 5 && near(corners[0], corners[4]) {
            corners.pop();
        }
        if corners.len() <= 1 {
            corners.clear();
            return Some(());
        }
        let [a, b, c, d] = corners[..] else { return None };
        let same = |a: f64, b: f64| (a - b).abs() < 1e-3;
        let is_even = same(a.x, b.x) && same(b.y, c.y) && same(c.x, d.x) && same(d.y, a.y);
        let is_odd = same(a.y, b.y) && same(b.x, c.x) && same(c.y, d.y) && same(d.x, a.x);
        if !is_even && !is_odd {
            return None;
        }
        rects.push(Rect::from_points(a, c));
        corners.clear();
        Some(())
    };
    for element in path.elements() {
        match element {
            PathEl::MoveTo(point) => {
                finish(&mut corners, &mut rects)?;
                corners.push(*point);
            }
            PathEl::LineTo(point) => corners.push(*point),
            PathEl::ClosePath => finish(&mut corners, &mut rects)?,
            _ => return None,
        }
        if corners.len() > 5 {
            return None;
        }
    }
    finish(&mut corners, &mut rects)?;
    Some(rects)
}

/// Some programs draw all lines of a table at once. If nobody can tell the difference, each becomes a path of its own, so
/// that rows can move apart.
fn separate(path: &BezPath, fill: bool, stroke: Option<f64>) -> Option<Vec<BezPath>> {
    const MANY: usize = 500;
    let mut parts: Vec<BezPath> = Vec::new();
    for element in path.elements() {
        match (element, parts.last_mut()) {
            (PathEl::MoveTo(_), _) | (_, None) => {
                if parts.len() >= MANY {
                    return None;
                }
                parts.push(BezPath::from_vec(vec![*element]));
            }
            (_, Some(part)) => part.push(*element),
        }
    }
    parts.retain(|part| part.elements().len() > 1);
    if parts.len() < 2 {
        return None;
    }
    let is_straight = |part: &BezPath| {
        part.segments().all(|segment| match segment {
            PathSeg::Line(line) => (line.p0.x - line.p1.x).abs() < 0.01 || (line.p0.y - line.p1.y).abs() < 0.01,
            _ => false,
        })
    };
    if !fill {
        return parts.iter().all(is_straight).then_some(parts);
    }
    // Areas that touch could show a gap between them, and where some overlap, they can cancel each other out.
    let mut places = parts.iter().map(as_rect).collect::<Option<Vec<Rect>>>()?;
    places.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let around = stroke.unwrap_or(0.0) + 0.02;
    let touches = places.iter().enumerate().any(|(i, place)| {
        let near = places[i + 1..].iter().take_while(|other| other.y0 < place.y1 + around);
        near.into_iter().any(|other| other.x0 < place.x1 + around && other.x1 > place.x0 - around)
    });
    (!touches).then_some(parts)
}

fn near(a: Point, b: Point) -> bool {
    (a - b).hypot() < 1e-3
}

/// Writes a path. Rectangles take one instruction.
fn push_path(out: &mut Vec<u8>, path: &BezPath) {
    let elements = path.elements();
    let mut i = 0;
    while i < elements.len() {
        if let [PathEl::MoveTo(a), PathEl::LineTo(b), PathEl::LineTo(c), PathEl::LineTo(d), PathEl::ClosePath, ..] =
            elements[i..]
            && a.y == b.y
            && b.x == c.x
            && c.y == d.y
            && d.x == a.x
        {
            for value in [a.x, a.y, c.x - a.x, c.y - a.y] {
                push_points(out, value);
                out.push(b' ');
            }
            out.extend_from_slice(b"re ");
            i += 5;
            continue;
        }
        let (points, operator): (&[Point], &[u8]) = match &elements[i] {
            PathEl::MoveTo(a) => (&[*a], b"m "),
            PathEl::LineTo(a) => (&[*a], b"l "),
            PathEl::QuadTo(a, b) => (&[*a, *b], b"v "),
            PathEl::CurveTo(a, b, c) => (&[*a, *b, *c], b"c "),
            PathEl::ClosePath => (&[], b"h "),
        };
        for point in points {
            push_points(out, point.x);
            out.push(b' ');
            push_points(out, point.y);
            out.push(b' ');
        }
        out.extend_from_slice(operator);
        i += 1;
    }
}

/// Whether something that uses these resources mixes its colours with what's below.
fn blends(resources: &Resources<'static>, seen: &mut Vec<ObjectIdentifier>) -> bool {
    let states = &resources.ext_g_states;
    let is_special = |state: Dict<'static>| match state.get::<Object>(b"BM") {
        Some(Object::Name(name)) => !matches!(&*name, b"Normal" | b"Compatible"),
        Some(Object::Array(_)) => true,
        _ => false,
    };
    states.keys().any(|key| states.get::<Dict>(&key).is_some_and(is_special))
        || forms(resources, seen).iter().any(|form| blends(form, seen))
}

fn has_text(resources: &Resources<'static>, seen: &mut Vec<ObjectIdentifier>) -> bool {
    !resources.fonts.is_empty() || forms(resources, seen).iter().any(|form| has_text(form, seen))
}

/// The resources of the forms among these resources that haven't been seen yet.
fn forms(resources: &Resources<'static>, seen: &mut Vec<ObjectIdentifier>) -> Vec<Resources<'static>> {
    let objects = &resources.x_objects;
    let mut found = Vec::new();
    for key in objects.keys() {
        let Some(object) = objects.get::<Stream>(&key) else { continue };
        let is_form = object.dict().get::<Name>(b"Subtype").as_deref() == Some(b"Form");
        if is_form && !seen.contains(&object.obj_id()) && seen.len() < 200 {
            seen.push(object.obj_id());
            found.extend(object.dict().get::<Dict>(b"Resources").map(Resources::new));
        }
    }
    found
}

/// A font that every program has, for fields without one.
fn usual_font() -> Option<Value> {
    let font = b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>> Tf";
    let mut instructions = UntypedIter::new(font);
    let font = instructions.next()?.operands().next()?.clone();
    Some(Value::Direct(font))
}

/// What an annotation looks like.
fn appearance(annotation: &Dict<'static>) -> Option<(Value, Stream<'static>)> {
    let looks = annotation.get::<Dict>(b"AP")?;
    match looks.get::<Object>(b"N")? {
        Object::Stream(stream) => Some((looks.get_raw::<Object>(b"N")?.into(), stream)),
        Object::Dict(states) => {
            // Without a state, it's the one that is called like the value.
            let value =
                || annotation.get::<Name>(b"V").or_else(|| annotation.get::<Dict>(b"Parent")?.get::<Name>(b"V"));
            let state = annotation.get::<Name>(b"AS").or_else(value)?;
            Some((states.get_raw::<Object>(&state)?.into(), states.get::<Stream>(&state)?))
        }
        _ => None,
    }
}
