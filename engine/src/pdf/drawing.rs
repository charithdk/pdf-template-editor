//! Turns SVG images into the shapes, colours and masks of a PDF, so that they are sharp at every size.
//!
//! All shapes are written with their final coordinates, as if the image had no transformations. That keeps the numbers
//! exact, and masks and patterns in the right place, which count from the origin of the form that they are in.

use crate::images::{self, encode};
use crate::pdf::images::add_pixels;
use crate::pdf::objects::{compressed, dict, factor, name, push_number, push_numbers, real};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::BTreeMap;
use std::sync::Arc;
use usvg::tiny_skia_path::{self, Path as Outline, PathBuilder, PathSegment, PathStroker, Point, Rect};
use usvg::{BaseGradient, BlendMode, ClipPath, Color, FillRule, Group, Image, ImageKind, LineCap, LineJoin, Mask};
use usvg::{MaskType, Node, Paint, PaintOrder, Path, Pattern, SpreadMethod, Stroke, Transform, Tree};

/// The longer side of a drawing has at least this size, so that numbers with three decimals are exact enough.
const LEAST_SIDE: f32 = 300.0;
/// Some programs can't read larger numbers.
const MOST_SIDE: f32 = 30_000.0;
/// Points that are nearer to each other are the same. After rounding, the piece between them could go anywhere, and
/// lines would get spikes there.
const NEAR: f32 = 0.003;
/// How far the area of a group reaches beyond what is in it. Its edges would look thinner otherwise.
const MARGIN: f32 = 0.01;
/// How often a gradient can repeat itself.
const MAX_REPEATS: f32 = 1000.0;
/// How often a pattern can. Programs would need forever for more.
const MAX_TILES: f32 = 1_000_000.0;
/// How many tiles are drawn one by one if a pattern would go wrong.
const MANY_TILES: f32 = 500.0;
/// How many dashes a line can have. Chrome doesn't draw the gaps of longer ones either.
const MAX_DASHES: f32 = 1_000_000.0;
/// How many small pieces of a drawing can be worked out here, one by one: parts of the edges of lines, tiles of patterns,
/// and repetitions of gradients. A file with a few lines could ask for billions.
const MAX_PIECES: f32 = 100_000.0;
/// How many steps there are from one end of a line to the other if its edge is worked out here. Numbers can hardly be more
/// exact, and it would take forever to try.
const STEPS: f32 = 100_000.0;

/// Adds a drawing that fills a square of 1 × 1, as images do.
pub fn add(doc: &mut Document, tree: &Tree) -> ObjectId {
    let size = tree.size();
    let side = size.width().max(size.height());
    let mut scale = 1.0;
    // With powers of ten, the numbers stay as short as they were.
    while side * scale < LEAST_SIDE {
        scale *= 10.0;
    }
    while side * scale > MOST_SIDE {
        scale /= 10.0;
    }
    let [width, height] = [size.width() * scale, size.height() * scale];
    let area = [0.0, 0.0, width, height];
    let (known, tiles, pieces) = (BTreeMap::new(), BTreeMap::new(), MAX_PIECES);
    let mut painter = Painter { doc, area, blends: false, is_gray: false, is_plain: true, known, tiles, pieces };
    let mut canvas = Canvas::default();
    painter.children(&mut canvas, tree.root(), Transform::from_scale(scale, scale));
    let mut entries = form(painter.area);
    if painter.blends {
        // What is behind the image has no influence on its colours.
        entries.set("Group", transparency());
        canvas.keep_open(painter.area);
    }
    // PDFs count from below.
    let matrix = [1.0 / width, 0.0, 0.0, -1.0 / height, 0.0, 1.0];
    entries.set("Matrix", matrix.map(factor).map(Object::Real).to_vec());
    painter.finish(canvas, entries)
}

/// The left, top, right and bottom edge of an area.
type Area = [f32; 4];

struct Painter<'a> {
    doc: &'a mut Document,
    /// The whole image.
    area: Area,
    /// Whether colours are mixed with what is behind them, in another way than by covering it.
    blends: bool,
    /// Whether only the brightness of colours counts, as in most masks. For SVG, that isn't quite the same as for PDFs.
    is_gray: bool,
    /// Whether there were no gradients, patterns and masks so far.
    is_plain: bool,
    /// What was added already.
    known: BTreeMap<Key, ObjectId>,
    tiles: BTreeMap<Key, Tile>,
    /// How many small pieces can still be worked out one by one.
    pieces: f32,
}

/// Something that is drawn again and again next to each other.
#[derive(Clone, Copy)]
struct Tile {
    form: ObjectId,
    size: [f32; 2],
    /// Where the first one goes.
    transform: Transform,
    is_plain: bool,
}

/// Where something is in the memory, and how it's drawn.
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
enum Key {
    Image(usize),
    Paint(usize, [u32; 6], bool),
}

/// What something is drawn on: the image itself, or a part that is put on it as a whole.
#[derive(Default)]
struct Canvas {
    content: String,
    /// The things that the content uses, by the kind that PDFs have for them.
    resources: BTreeMap<&'static str, Resources>,
    has_lines: bool,
}

#[derive(Default)]
struct Resources {
    all: Vec<Object>,
    /// The number of each one, by what it says.
    numbers: BTreeMap<String, usize>,
}

impl Canvas {
    /// The name by which the content can use something.
    fn name_of(&mut self, kind: &'static str, resource: Object) -> String {
        let Resources { all, numbers } = self.resources.entry(kind).or_default();
        let number = *numbers.entry(format!("{resource:?}")).or_insert_with(|| {
            all.push(resource);
            all.len()
        });
        format!("{}{number}", &kind[..1])
    }

    /// Draws something that was finished on its own.
    fn put(&mut self, object: ObjectId, transform: Transform) {
        let name = self.name_of("XObject", object.into());
        if transform.is_identity() {
            self.content.push_str(&format!("/{name} Do\n"));
        } else {
            let numbers = parts(transform).map(|number| factor(number).to_string()).join(" ");
            self.content.push_str(&format!("q\n{numbers} cm\n/{name} Do\nQ\n"));
        }
    }

    /// Changes how everything that follows is put on what is there already.
    fn set_state(&mut self, state: Dictionary) {
        if !state.is_empty() {
            let name = self.name_of("ExtGState", state.into());
            self.content.push_str(&format!("/{name} gs\n"));
        }
    }

    /// Sets the colour for shapes or for lines. Shades of gray have only one part.
    fn set_color(&mut self, color: &[f32], is_line: bool) {
        push_numbers(&mut self.content, color);
        self.content.push_str(match (color.len(), is_line) {
            (1, false) => "g\n",
            (1, true) => "G\n",
            (_, false) => "rg\n",
            (_, true) => "RG\n",
        });
    }

    fn push_outline(&mut self, outline: &Outline) {
        let content = &mut self.content;
        let mut push = |points: &[Point], operator: &str| {
            points.iter().for_each(|point| push_numbers(content, &[point.x, point.y]));
            content.push_str(operator);
        };
        let is_near = |a: Point, b: Point| (a.x - b.x).abs() < NEAR && (a.y - b.y).abs() < NEAR;
        let mut start = Point::zero();
        let mut last = start;
        // A line that goes nowhere is a dot, but only if there's nothing else.
        let mut is_dot = false;
        for segment in outline.segments() {
            let (handles, to) = match segment {
                PathSegment::MoveTo(to) => {
                    push(&[to], "m\n");
                    (start, last, is_dot) = (to, to, true);
                    continue;
                }
                PathSegment::Close => {
                    push(&[], "h\n");
                    last = start;
                    continue;
                }
                PathSegment::LineTo(to) => (None, to),
                // PDFs only know the curves with two handles.
                PathSegment::QuadTo(handle, to) => {
                    let toward = |end: f32, handle: f32| end + (handle - end) * 2.0 / 3.0;
                    let near = |end: Point| Point::from_xy(toward(end.x, handle.x), toward(end.y, handle.y));
                    (Some([near(last), near(to)]), to)
                }
                PathSegment::CubicTo(a, b, to) => (Some([a, b]), to),
            };
            let to = if is_near(to, start) { start } else { to };
            let is_short = is_near(to, last) && handles.iter().flatten().all(|handle| is_near(*handle, last));
            if is_short && !is_dot {
                continue;
            }
            match handles {
                Some([a, b]) => push(&[a, b, to], "c\n"),
                None => push(&[to], "l\n"),
            }
            (last, is_dot) = (to, false);
        }
    }

    /// Fills an area with nothing. Chrome looks at what is in a group to find out how large it is, and forgets how thick
    /// curved lines are.
    fn keep_open(&mut self, [left, top, right, bottom]: Area) {
        if self.has_lines {
            let shapes = std::mem::take(&mut self.content);
            self.content.push_str("q\n");
            self.set_state(opacity(0.0));
            push_numbers(&mut self.content, &[left, top, right - left, bottom - top]);
            self.content.push_str("re f\nQ\n");
            self.content.push_str(&shapes);
        }
    }
}

/// How a part of the image is put on what is there already.
struct Layer<'a> {
    clip: Option<&'a ClipPath>,
    mask: Option<&'a Mask>,
    opacity: f32,
    blend: &'static str,
    is_isolated: bool,
    /// What is in it lies in here.
    area: Area,
}

/// What a clip path leaves of an image.
enum Cut {
    Nothing,
    /// The operators that cut everything off which is outside of it.
    Simple(String),
    /// A mask that does the same.
    Masked(Dictionary),
}

impl Painter<'_> {
    fn children(&mut self, canvas: &mut Canvas, group: &Group, transform: Transform) {
        for node in group.children() {
            match node {
                Node::Group(group) => self.group(canvas, group, transform),
                Node::Path(path) => self.path(canvas, path, transform, 1.0),
                Node::Image(image) => self.image(canvas, image, transform),
                Node::Text(text) => self.group(canvas, text.flattened(), transform),
            }
        }
    }

    fn group(&mut self, canvas: &mut Canvas, group: &Group, outer: Transform) {
        let transform = outer.pre_concat(group.transform());
        // A group with nothing in it has no area.
        let area = group.layer_bounding_box().and_then(|area| area.transform(transform));
        let Some(area) = area.and_then(|area| self.visible(area.to_rect())) else { return };
        let layer = Layer {
            clip: group.clip_path(),
            mask: group.mask(),
            opacity: group.opacity().get(),
            blend: blend_mode(group.blend_mode()),
            is_isolated: group.isolate(),
            area,
        };
        // One shape alone can be transparent itself.
        if let [Node::Path(path)] = group.children()
            && (path.fill().is_none() || path.stroke().is_none())
            && layer.clip.is_none()
            && layer.mask.is_none()
            && layer.blend == "Normal"
        {
            return self.path(canvas, path, transform, layer.opacity);
        }
        self.layer(canvas, layer, transform, |painter, canvas| painter.children(canvas, group, transform));
    }

    fn color(&self, Color { red, green, blue }: Color) -> Vec<f32> {
        let [red, green, blue] = [red, green, blue].map(|part| f32::from(part) / 255.0);
        if self.is_gray { vec![0.2125 * red + 0.7154 * green + 0.0721 * blue] } else { vec![red, green, blue] }
    }

    /// The part of an area that is inside the image, with a little more around it.
    fn visible(&self, area: Rect) -> Option<Area> {
        let margin = MARGIN * self.area[2].max(self.area[3]);
        let [left, top, right, bottom] = self.area;
        let area = [
            (area.left() - margin).max(left),
            (area.top() - margin).max(top),
            (area.right() + margin).min(right),
            (area.bottom() + margin).min(bottom),
        ];
        (area[0] < area[2] && area[1] < area[3]).then_some(area)
    }

    fn layer(
        &mut self,
        canvas: &mut Canvas,
        layer: Layer,
        transform: Transform,
        draw: impl FnOnce(&mut Self, &mut Canvas),
    ) {
        let mut cuts = String::new();
        let mut masks = Vec::new();
        for clip in std::iter::successors(layer.clip, |clip| clip.clip_path()) {
            match self.cut(clip, transform, layer.area) {
                Cut::Nothing => return,
                Cut::Simple(operators) => cuts.push_str(&operators),
                Cut::Masked(mask) => masks.push(mask),
            }
        }
        for mask in std::iter::successors(layer.mask, |mask| mask.mask()) {
            masks.push(self.mask(mask, transform, layer.area));
        }
        let is_plain = layer.opacity == 1.0 && layer.blend == "Normal" && !layer.is_isolated && masks.is_empty();
        if is_plain && cuts.is_empty() {
            return draw(self, canvas);
        }
        if is_plain {
            canvas.content.push_str("q\n");
            canvas.content.push_str(&cuts);
            draw(self, canvas);
            canvas.content.push_str("Q\n");
            return;
        }
        let mut inner = Canvas::default();
        draw(self, &mut inner);
        let mut whole = self.finish_group(inner, layer.area);
        // Only one mask can count at a time.
        while masks.len() > 1 {
            let mut masked = Canvas::default();
            masked.set_state(masks.pop().map(|mask| dict([("SMask", mask.into())])).unwrap_or_default());
            masked.put(whole, Transform::identity());
            whole = self.finish_group(masked, layer.area);
        }
        let mut state = opacity(layer.opacity);
        if layer.blend != "Normal" {
            state.set("BM", name(layer.blend));
            self.blends = true;
        }
        if let Some(mask) = masks.pop() {
            state.set("SMask", mask);
        }
        canvas.content.push_str("q\n");
        canvas.content.push_str(&cuts);
        canvas.set_state(state);
        canvas.put(whole, Transform::identity());
        canvas.content.push_str("Q\n");
    }

    /// The simplest way to cut everything off that is outside of a clip path. That works for one shape, and for several
    /// that are apart from each other. Others would need the sum of all shapes.
    fn cut(&mut self, clip: &ClipPath, transform: Transform, area: Area) -> Cut {
        let transform = transform.pre_concat(clip.transform());
        let mut shapes = Some(Vec::new());
        collect_shapes(clip.root(), transform, &mut shapes);
        if let Some(shapes) = shapes {
            let Some((_, rule)) = shapes.first() else { return Cut::Nothing };
            let is_alone = |index: usize, (outline, other): &(Outline, FillRule)| {
                let touches = |(other, _): &(Outline, FillRule)| other.bounds().intersect(&outline.bounds()).is_some();
                rule == other && !shapes[index + 1..].iter().any(touches)
            };
            const MANY: usize = 50;
            if shapes.len() < MANY && shapes.iter().enumerate().all(|(index, shape)| is_alone(index, shape)) {
                let mut canvas = Canvas::default();
                shapes.iter().for_each(|(outline, _)| canvas.push_outline(outline));
                canvas.content.push_str(if *rule == FillRule::EvenOdd { "W* n\n" } else { "W n\n" });
                return Cut::Simple(canvas.content);
            }
        }
        let mut canvas = Canvas::default();
        canvas.content.push_str("1 g\n");
        self.clip_shapes(&mut canvas, clip.root(), transform, area);
        Cut::Masked(self.finish_mask(canvas, area, "Luminosity"))
    }

    /// Fills everything that a clip path leaves over.
    fn clip_shapes(&mut self, canvas: &mut Canvas, group: &Group, transform: Transform, area: Area) {
        for node in group.children() {
            match node {
                Node::Path(path) => {
                    if let Some((outline, rule)) = shape(path, transform) {
                        canvas.push_outline(&outline);
                        canvas.content.push_str(if rule == FillRule::EvenOdd { "f*\n" } else { "f\n" });
                    }
                }
                Node::Text(text) => self.clip_shapes(canvas, text.flattened(), transform, area),
                Node::Group(group) => {
                    let transform = transform.pre_concat(group.transform());
                    let clip = group.clip_path();
                    let layer = Layer { clip, mask: None, opacity: 1.0, blend: "Normal", is_isolated: false, area };
                    self.layer(canvas, layer, transform, |painter, canvas| {
                        if clip.is_some() {
                            canvas.content.push_str("1 g\n");
                        }
                        painter.clip_shapes(canvas, group, transform, area);
                    });
                }
                Node::Image(_) => {}
            }
        }
    }

    fn mask(&mut self, mask: &Mask, transform: Transform, area: Area) -> Dictionary {
        let mut canvas = Canvas::default();
        let is_gray = std::mem::replace(&mut self.is_gray, true);
        if let Some(outline) = PathBuilder::from_rect(mask.rect().to_rect()).transform(transform) {
            canvas.push_outline(&outline);
            canvas.content.push_str("W n\n");
            self.children(&mut canvas, mask.root(), transform);
        }
        self.is_gray = is_gray;
        let kind = if mask.kind() == MaskType::Alpha { "Alpha" } else { "Luminosity" };
        self.finish_mask(canvas, area, kind)
    }

    /// Draws a shape, more transparent than it is by itself if `share` is less than 1.
    fn path(&mut self, canvas: &mut Canvas, path: &Path, transform: Transform, share: f32) {
        if !path.is_visible() {
            return;
        }
        let shape = shape(path, transform);
        let filled = path.fill().zip(shape.as_ref()).map(|(fill, (outline, rule))| {
            let operator = if *rule == FillRule::EvenOdd { "f*" } else { "f" };
            (fill.paint(), share * fill.opacity().get(), outline, operator)
        });
        let line = path.stroke().and_then(|stroke| Line::new(path, stroke, transform, &mut self.pieces));
        // What is filled and has a border needs its outline only once.
        if let (Some((Paint::Color(inside), 1.0, outline, operator)), Some(line)) = (&filled, &line)
            && let (Paint::Color(border), 1.0) = (line.stroke.paint(), line.stroke.opacity().get())
            && !line.settings.is_empty()
            && path.paint_order() == PaintOrder::FillAndStroke
        {
            canvas.content.push_str("q\n");
            canvas.set_color(&self.color(*inside), false);
            canvas.set_color(&self.color(*border), true);
            canvas.content.push_str(&line.settings);
            canvas.push_outline(outline);
            canvas.content.push_str(if *operator == "f*" { "B*\nQ\n" } else { "B\nQ\n" });
            canvas.has_lines = true;
            return;
        }
        let fill = |painter: &mut Self, canvas: &mut Canvas| {
            if let Some((paint, opacity, outline, operator)) = &filled {
                painter.paint(canvas, paint, *opacity, transform, Shape { outline, settings: "", operator });
            }
        };
        let stroke = |painter: &mut Self, canvas: &mut Canvas| {
            let Some(Line { stroke, outline, settings }) = &line else { return };
            let operator = if settings.is_empty() { "f" } else { "S" };
            let shape = Shape { outline, settings, operator };
            painter.paint(canvas, stroke.paint(), share * stroke.opacity().get(), transform, shape);
        };
        if path.paint_order() == PaintOrder::FillAndStroke {
            fill(self, canvas);
            stroke(self, canvas);
        } else {
            stroke(self, canvas);
            fill(self, canvas);
        }
    }

    /// Fills or draws one outline.
    fn paint(&mut self, canvas: &mut Canvas, paint: &Paint, share: f32, transform: Transform, shape: Shape) {
        let mut state = opacity(share);
        let mut colors = Canvas::default();
        let is_line = shape.operator == "S";
        if let Paint::Color(color) = paint {
            colors.set_color(&self.color(*color), is_line);
        } else {
            let area = if is_line { Some(self.area) } else { self.visible(shape.outline.bounds()) };
            let Some(area) = area else { return };
            let pattern = match paint {
                Paint::Pattern(pattern) => self.pattern(canvas, pattern, share, transform, area, shape),
                _ => self.gradient(paint, transform, area),
            };
            self.is_plain = false;
            let Some(pattern) = pattern else { return };
            if let Some((inner_share, mask)) = self.fading(paint, transform, area) {
                state = opacity(share * inner_share);
                if let Some(mask) = mask {
                    state.set("SMask", mask);
                }
            }
            let name = canvas.name_of("Pattern", pattern.into());
            let [space, color] = if is_line { ["CS", "SCN"] } else { ["cs", "scn"] };
            colors.content.push_str(&format!("/Pattern {space} /{name} {color}\n"));
        }
        // Only colours can stay as they are for the next shape.
        let changes_more = !state.is_empty() || !shape.settings.is_empty();
        if changes_more {
            canvas.content.push_str("q\n");
        }
        canvas.set_state(state);
        canvas.content.push_str(&colors.content);
        canvas.content.push_str(shape.settings);
        canvas.push_outline(shape.outline);
        canvas.content.push_str(shape.operator);
        canvas.content.push('\n');
        canvas.has_lines |= is_line;
        if changes_more {
            canvas.content.push_str("Q\n");
        }
    }

    /// The colours of a gradient, as PDFs have it.
    fn gradient(&mut self, paint: &Paint, transform: Transform, area: Area) -> Option<ObjectId> {
        let gradient = Gradient::new(paint, transform)?;
        let key = Key::Paint(gradient.place, parts(gradient.transform).map(f32::to_bits), self.is_gray);
        // Gradients that repeat themselves only reach as far as they have to.
        let is_same_everywhere = gradient.base.spread_method() == SpreadMethod::Pad;
        if let Some(known) = self.known.get(&key).filter(|_| is_same_everywhere) {
            return Some(*known);
        }
        let colors: Vec<_> = gradient.base.stops().iter().map(|stop| self.color(stop.color())).collect();
        let added = self.shading(&gradient, area, colors)?;
        self.known.insert(key, added);
        Some(added)
    }

    /// Finds a pattern for something that is drawn again and again. If there's none, the shape is finished already: Chrome
    /// leaves out masks that are in patterns, and gradients in them are in the wrong place.
    fn pattern(
        &mut self,
        canvas: &mut Canvas,
        pattern: &Arc<Pattern>,
        share: f32,
        transform: Transform,
        area: Area,
        shape: Shape,
    ) -> Option<ObjectId> {
        let transform = transform.pre_concat(pattern.transform());
        let place = Arc::as_ptr(pattern) as usize;
        let key = Key::Paint(place, parts(transform).map(f32::to_bits), self.is_gray);
        let tile = match self.tiles.get(&key) {
            Some(tile) => *tile,
            None => self.tile(pattern, transform)?,
        };
        self.tiles.insert(key.clone(), tile);
        let [width, height] = tile.size;
        let [left, top, right, bottom] = seen_from(tile.transform, area)?;
        let (columns, rows) = ([left / width, right / width], [top / height, bottom / height]);
        let [columns, rows] = [columns, rows].map(|[from, to]| [from.floor(), to.ceil()]);
        let count = (columns[1] - columns[0]) * (rows[1] - rows[0]);
        if !(1.0..=MAX_TILES).contains(&count) {
            return None;
        }
        let most = match shape.operator {
            "S" => 0.0,
            _ if tile.is_plain => 1.0,
            _ => MANY_TILES.min(self.pieces),
        };
        if count > most {
            if let Some(known) = self.known.get(&key) {
                return Some(*known);
            }
            let mut cell = Canvas::default();
            cell.put(tile.form, Transform::identity());
            let entries = dict([
                ("Type", name("Pattern")),
                ("PatternType", 1.into()),
                ("PaintType", 1.into()),
                ("TilingType", 1.into()),
                ("BBox", [0.0, 0.0, width, height].map(real).to_vec().into()),
                ("XStep", Object::Real(factor(width))),
                ("YStep", Object::Real(factor(height))),
                ("Matrix", matrix(tile.transform).into()),
            ]);
            let added = self.finish(cell, entries);
            self.known.insert(key, added);
            return Some(added);
        }
        self.pieces -= count;
        let layer = Layer { clip: None, mask: None, opacity: share, blend: "Normal", is_isolated: false, area };
        self.layer(canvas, layer, transform, |_, canvas| {
            canvas.content.push_str("q\n");
            canvas.push_outline(shape.outline);
            canvas.content.push_str(if shape.operator == "f*" { "W* n\n" } else { "W n\n" });
            for row in rows[0] as i32..rows[1] as i32 {
                for column in columns[0] as i32..columns[1] as i32 {
                    let place = tile.transform.pre_translate(column as f32 * width, row as f32 * height);
                    canvas.put(tile.form, place);
                }
            }
            canvas.content.push_str("Q\n");
        });
        None
    }

    fn tile(&mut self, pattern: &Pattern, transform: Transform) -> Option<Tile> {
        let rect = pattern.rect();
        let (across, down) = transform.get_scale();
        let scale = across.max(down);
        if !transform.is_valid() || !scale.is_finite() {
            return None;
        }
        let size = [rect.width() * scale, rect.height() * scale];
        if !size.iter().all(|side| side.is_normal()) {
            return None;
        }
        let area = [0.0, 0.0, size[0], size[1]];
        let mut canvas = Canvas::default();
        let whole = std::mem::replace(&mut self.area, area);
        let was_plain = std::mem::replace(&mut self.is_plain, true);
        self.children(&mut canvas, pattern.root(), Transform::from_scale(scale, scale));
        let is_plain = std::mem::replace(&mut self.is_plain, was_plain);
        self.area = whole;
        let transform = transform.pre_translate(rect.x(), rect.y()).pre_scale(1.0 / scale, 1.0 / scale);
        Some(Tile { form: self.finish(canvas, form(area)), size, transform, is_plain })
    }

    /// How opaque a gradient is, if it isn't always fully, and a mask if that isn't the same everywhere.
    fn fading(&mut self, paint: &Paint, transform: Transform, area: Area) -> Option<(f32, Option<Dictionary>)> {
        let gradient = Gradient::new(paint, transform)?;
        let stops = gradient.base.stops();
        let first = stops.first()?.opacity().get();
        if stops.iter().all(|stop| stop.opacity().get() == first) {
            return (first < 1.0).then_some((first, None));
        }
        let shades = stops.iter().map(|stop| vec![stop.opacity().get()]).collect();
        let pattern = self.shading(&gradient, area, shades)?;
        let mut canvas = Canvas::default();
        let name = canvas.name_of("Pattern", pattern.into());
        canvas.content.push_str(&format!("/Pattern cs /{name} scn\n"));
        let [left, top, right, bottom] = area;
        push_numbers(&mut canvas.content, &[left, top, right - left, bottom - top]);
        canvas.content.push_str("re f\n");
        Some((1.0, Some(self.finish_mask(canvas, area, "Luminosity"))))
    }

    /// Adds a gradient as a pattern, with a colour for each of its stops.
    fn shading(&mut self, gradient: &Gradient, area: Area, colors: Vec<Vec<f32>>) -> Option<ObjectId> {
        let space = if colors.first()?.len() == 1 { "DeviceGray" } else { "DeviceRGB" };
        let [from, to] = gradient.range(area, MAX_REPEATS.min(self.pieces))?;
        let is_repeated = gradient.base.spread_method() != SpreadMethod::Pad;
        if is_repeated {
            self.pieces -= to - from;
        }
        // What is beyond the last stop has its colour.
        let reach = if is_repeated { 1.0 } else { to };
        let stops = gradient.base.stops().iter().map(|stop| stop.offset().get() / reach);
        let mut function = blend(&stops.zip(colors).collect::<Vec<_>>())?;
        if is_repeated {
            let turns = gradient.base.spread_method() == SpreadMethod::Reflect;
            let function_id = self.doc.add_object(function);
            let numbers = from as i64..to as i64;
            let encode =
                |number: i64| if turns && number % 2 != 0 { [1.into(), 0.into()] } else { [0.into(), 1.into()] };
            let encode: Vec<Object> = numbers.clone().flat_map(encode).collect();
            let bounds: Vec<Object> = numbers.clone().skip(1).map(Object::from).collect();
            let functions: Vec<Object> = numbers.map(|_| function_id.into()).collect();
            function = dict([
                ("FunctionType", 3.into()),
                ("Domain", vec![(from as i64).into(), (to as i64).into()].into()),
                ("Functions", functions.into()),
                ("Bounds", bounds.into()),
                ("Encode", encode.into()),
            ]);
        }
        let mut shading = dict([
            ("ShadingType", if gradient.focus.is_some() { 3.into() } else { 2.into() }),
            ("ColorSpace", name(space)),
            ("Coords", gradient.coordinates([from, to]).into()),
            ("Function", self.doc.add_object(function).into()),
            ("Extend", vec![true.into(), true.into()].into()),
        ]);
        if is_repeated {
            shading.set("Domain", vec![(from as i64).into(), (to as i64).into()]);
        }
        let shading = self.doc.add_object(shading);
        Some(self.doc.add_object(dict([
            ("Type", name("Pattern")),
            ("PatternType", 2.into()),
            ("Shading", shading.into()),
            ("Matrix", matrix(gradient.transform).into()),
        ])))
    }

    fn image(&mut self, canvas: &mut Canvas, image: &Image, transform: Transform) {
        if !image.is_visible() {
            return;
        }
        let (width, height) = (image.size().width(), image.size().height());
        match image.kind() {
            ImageKind::JPEG(data) | ImageKind::PNG(data) => {
                let key = Key::Image(Arc::as_ptr(data) as usize);
                let known = self.known.get(&key).copied();
                if let Some(id) = known.or_else(|| Some(add_pixels(self.doc, &encode(data)?))) {
                    self.known.insert(key, id);
                    let [a, b, c, d, e, f] = images::upright(data, [width, height]);
                    // Here, everything counts from the top.
                    canvas.put(id, transform.pre_concat(Transform::from_row(a, -b, c, -d, e, height - f)));
                }
            }
            ImageKind::SVG(tree) => {
                let edges = Rect::from_xywh(0.0, 0.0, width, height).map(PathBuilder::from_rect);
                if let Some(outline) = edges.and_then(|edges| edges.transform(transform)) {
                    canvas.content.push_str("q\n");
                    canvas.push_outline(&outline);
                    canvas.content.push_str("W n\n");
                    self.children(canvas, tree.root(), transform);
                    canvas.content.push_str("Q\n");
                }
            }
            ImageKind::GIF(_) | ImageKind::WEBP(_) => {}
        }
    }

    fn finish(&mut self, canvas: Canvas, mut entries: Dictionary) -> ObjectId {
        let mut resources = Dictionary::new();
        for (kind, Resources { all, .. }) in canvas.resources {
            let mut named = Dictionary::new();
            for (index, resource) in all.into_iter().enumerate() {
                named.set(format!("{}{}", &kind[..1], index + 1), resource);
            }
            resources.set(kind, named);
        }
        entries.set("Resources", resources);
        self.doc.add_object(compressed(entries, canvas.content.into_bytes()))
    }

    /// Something that is put on the image as a whole.
    fn finish_group(&mut self, mut canvas: Canvas, area: Area) -> ObjectId {
        let mut entries = form(area);
        entries.set("Group", transparency());
        canvas.keep_open(area);
        self.finish(canvas, entries)
    }

    fn finish_mask(&mut self, canvas: Canvas, area: Area, kind: &str) -> Dictionary {
        self.is_plain = false;
        let group = self.finish_group(canvas, area);
        dict([("S", name(kind)), ("G", group.into())])
    }
}

/// What a form has besides its content.
fn form([left, top, right, bottom]: Area) -> Dictionary {
    dict([
        ("Type", name("XObject")),
        ("Subtype", name("Form")),
        ("BBox", [left, top, right, bottom].map(real).to_vec().into()),
    ])
}

fn transparency() -> Dictionary {
    dict([("S", name("Transparency")), ("CS", name("DeviceRGB")), ("I", true.into())])
}

/// An outline, and how to draw it.
#[derive(Clone, Copy)]
struct Shape<'a> {
    outline: &'a Outline,
    /// The operators that say how a line looks.
    settings: &'a str,
    operator: &'a str,
}

/// The line around a shape.
struct Line<'a> {
    stroke: &'a Stroke,
    outline: Outline,
    /// The operators that say how the line looks. There are none if the outline is the edge of the line, and has to be
    /// filled. That's necessary for a line that is thicker in one direction than in the other, because all shapes have
    /// their final coordinates. It's also done for gradients and patterns, because Chrome cuts off parts of such lines,
    /// and for dots, which Firefox leaves out. If the edge has too many parts, the line is only about right.
    settings: String,
}

impl<'a> Line<'a> {
    fn new(path: &Path, stroke: &'a Stroke, transform: Transform, pieces: &mut f32) -> Option<Line<'a>> {
        let Transform { sx, ky, kx, sy, .. } = transform;
        let (across, down) = (sx.hypot(ky), kx.hypot(sy));
        let is_even = (across - down).abs() <= 0.001 * across && (sx * kx + ky * sy).abs() <= 0.001 * across * down;
        if (!is_even || has_dots(path.data()) || !matches!(stroke.paint(), Paint::Color(_)))
            && let Some(edge) = Edge::new(path.data(), stroke, across.max(down), pieces)
        {
            let outline = edge.outline()?;
            *pieces -= outline.len() as f32;
            let outline = outline.transform(transform.pre_concat(edge.place))?;
            return Some(Line { stroke, outline, settings: String::new() });
        }
        let scale = if is_even { across } else { (across * down).sqrt() };
        let mut settings = String::new();
        push_number(&mut settings, (stroke.width().get() * scale).max(0.001));
        settings.push_str(" w\n");
        match stroke.linecap() {
            LineCap::Butt => {}
            LineCap::Round => settings.push_str("1 J\n"),
            LineCap::Square => settings.push_str("2 J\n"),
        }
        match stroke.linejoin() {
            LineJoin::Miter | LineJoin::MiterClip => {
                push_number(&mut settings, stroke.miterlimit().get());
                settings.push_str(" M\n");
            }
            LineJoin::Round => settings.push_str("1 j\n"),
            LineJoin::Bevel => settings.push_str("2 j\n"),
        }
        let dashes = if count_dashes(path.data(), stroke) <= MAX_DASHES { stroke.dasharray() } else { None };
        let dashes: Vec<f32> = dashes.unwrap_or_default().iter().map(|dash| dash * scale).collect();
        // They can't all become nothing when they are rounded.
        if dashes.iter().any(|dash| *dash >= 0.001) {
            let length: f32 = dashes.iter().sum();
            settings.push('[');
            push_numbers(&mut settings, &dashes);
            settings.push_str("] ");
            push_number(&mut settings, (stroke.dashoffset() * scale).rem_euclid(length));
            settings.push_str(" d\n");
        }
        Some(Line { stroke, outline: path.data().clone().transform(transform)?, settings })
    }
}

/// A line whose edge can be worked out.
struct Edge {
    path: Outline,
    stroke: tiny_skia_path::Stroke,
    /// How large one unit is in the end.
    detail: f32,
    /// Numbers are the most exact around zero, so the path was moved there. This moves it back.
    place: Transform,
}

impl Edge {
    /// Prepares a path that is enlarged by `scale` in the end. There's no edge if it would have too many pieces.
    fn new(path: &Outline, stroke: &Stroke, scale: f32, pieces: &mut f32) -> Option<Edge> {
        // Curves alone give at least about 16 parts, straight lines and dashes about four.
        let dashes = count_dashes(path, stroke);
        let is_curve = |segment: &PathSegment| matches!(segment, PathSegment::QuadTo(..) | PathSegment::CubicTo(..));
        let curves = path.segments().filter(is_curve).count();
        if 12.0 * curves as f32 + 4.0 * (path.len() as f32 + dashes) > *pieces {
            return None;
        }
        let bounds = path.bounds();
        let size = bounds.width().max(bounds.height()) + stroke.width().get();
        // The squares of other numbers would be too large or too small.
        if !(1e-9..1e9).contains(&size) {
            return None;
        }
        let (x, y) = (bounds.left() + bounds.width() / 2.0, bounds.top() + bounds.height() / 2.0);
        let mut path = path.clone().transform(Transform::from_translate(-x, -y))?;
        let stroke = stroke.to_tiny_skia();
        // Curves have to look round in large pictures, too.
        let detail = (4.0 * scale).min(STEPS / size);
        if let Some(dashed) = stroke.dash.as_ref().and_then(|dash| path.dash(dash, detail)) {
            path = dashed;
        }
        let edge = Edge { path, stroke, detail, place: Transform::from_translate(x, y) };
        if edge.has_at_most(*pieces) {
            return Some(edge);
        }
        // Trying takes its time, too, and there could be many more such lines.
        *pieces /= 2.0;
        None
    }

    /// Whether it's not too much work. Some curves alone give thousands of parts, so the segments are tried one by one.
    fn has_at_most(&self, most: f32) -> bool {
        let mut stroke = self.stroke.clone();
        if stroke.line_join == tiny_skia_path::LineJoin::Round {
            stroke.line_cap = tiny_skia_path::LineCap::Round;
        }
        let mut stroker = PathStroker::new();
        let mut start = Point::zero();
        let mut last = start;
        let mut count = 0;
        self.path.segments().all(|segment| {
            let mut part = PathBuilder::new();
            part.move_to(last.x, last.y);
            match segment {
                PathSegment::MoveTo(to) => {
                    (start, last) = (to, to);
                    return true;
                }
                PathSegment::LineTo(to) => part.line_to(to.x, to.y),
                PathSegment::QuadTo(a, to) => part.quad_to(a.x, a.y, to.x, to.y),
                PathSegment::CubicTo(a, b, to) => part.cubic_to(a.x, a.y, b.x, b.y, to.x, to.y),
                PathSegment::Close => part.line_to(start.x, start.y),
            }
            last = part.last_point().unwrap_or(start);
            let part = part.finish().and_then(|part| stroker.stroke(&part, &stroke, self.detail));
            count += part.map_or(0, |part| part.len());
            count as f32 <= most
        })
    }

    fn outline(&self) -> Option<Outline> {
        self.path.stroke(&self.stroke, self.detail)
    }
}

fn count_dashes(path: &Outline, stroke: &Stroke) -> f32 {
    let count = |dashes: &[f32]| length(path) / dashes.iter().sum::<f32>() * dashes.len() as f32 / 2.0;
    stroke.dasharray().map_or(0.0, count)
}

/// About how long an outline is. Curves are measured along their handles.
fn length(outline: &Outline) -> f32 {
    let mut start = Point::zero();
    let mut last = start;
    let mut length = 0.0;
    for segment in outline.segments() {
        let points = match segment {
            PathSegment::MoveTo(to) => {
                (start, last) = (to, to);
                continue;
            }
            PathSegment::LineTo(to) => [last, last, to],
            PathSegment::QuadTo(a, to) => [last, a, to],
            PathSegment::CubicTo(a, b, to) => [a, b, to],
            PathSegment::Close => [last, last, start],
        };
        for point in points {
            length += last.distance(point);
            last = point;
        }
    }
    length
}

/// Whether a part of an outline goes nowhere. It can still be visible, if the line has round or square ends.
fn has_dots(outline: &Outline) -> bool {
    let mut start = Point::zero();
    let (mut found, mut is_dot) = (false, false);
    for segment in outline.segments() {
        is_dot &= match segment {
            PathSegment::MoveTo(to) => {
                found |= is_dot;
                (start, is_dot) = (to, true);
                true
            }
            PathSegment::LineTo(to) => to == start,
            PathSegment::QuadTo(a, to) => [a, to] == [start; 2],
            PathSegment::CubicTo(a, b, to) => [a, b, to] == [start; 3],
            PathSegment::Close => true,
        };
    }
    found || is_dot
}

/// The outline of a shape that can be filled. Straight lines can't.
fn shape(path: &Path, transform: Transform) -> Option<(Outline, FillRule)> {
    let bounds = path.data().bounds();
    if !path.is_visible() || bounds.width() == 0.0 || bounds.height() == 0.0 {
        return None;
    }
    Some((path.data().clone().transform(transform)?, path.fill()?.rule()))
}

/// Finds the shapes of a clip path. There are none if some of them are cut off themselves.
fn collect_shapes(group: &Group, transform: Transform, shapes: &mut Option<Vec<(Outline, FillRule)>>) {
    for node in group.children() {
        match node {
            Node::Path(path) => {
                if let Some(shapes) = shapes {
                    shapes.extend(shape(path, transform));
                }
            }
            Node::Group(group) if group.clip_path().is_some() => *shapes = None,
            Node::Group(group) => collect_shapes(group, transform.pre_concat(group.transform()), shapes),
            Node::Text(text) => collect_shapes(text.flattened(), transform, shapes),
            Node::Image(_) => {}
        }
    }
}

fn opacity(share: f32) -> Dictionary {
    match share {
        1.0 => Dictionary::new(),
        _ => dict([("ca", real(share)), ("CA", real(share))]),
    }
}

fn parts(Transform { sx, ky, kx, sy, tx, ty }: Transform) -> [f32; 6] {
    [sx, ky, kx, sy, tx, ty]
}

fn matrix(transform: Transform) -> Vec<Object> {
    parts(transform).map(factor).map(Object::Real).to_vec()
}

/// The corners of an area in the space that a transformation comes from.
fn corners(transform: Transform, [left, top, right, bottom]: Area) -> Option<[Point; 4]> {
    let mut corners = [(left, top), (right, top), (left, bottom), (right, bottom)].map(Point::from);
    transform.invert()?.map_points(&mut corners);
    Some(corners)
}

/// The smallest area with all of these corners in it.
fn seen_from(transform: Transform, area: Area) -> Option<Area> {
    let corners = corners(transform, area)?;
    let least = |values: [f32; 4]| values.into_iter().fold(f32::MAX, f32::min);
    let most = |values: [f32; 4]| values.into_iter().fold(f32::MIN, f32::max);
    let (x, y) = (corners.map(|corner| corner.x), corners.map(|corner| corner.y));
    Some([least(x), least(y), most(x), most(y)])
}

fn blend_mode(mode: BlendMode) -> &'static str {
    match mode {
        // PDFs have nothing like the last one.
        BlendMode::Normal | BlendMode::PlusLighter => "Normal",
        BlendMode::Multiply => "Multiply",
        BlendMode::Screen => "Screen",
        BlendMode::Overlay => "Overlay",
        BlendMode::Darken => "Darken",
        BlendMode::Lighten => "Lighten",
        BlendMode::ColorDodge => "ColorDodge",
        BlendMode::ColorBurn => "ColorBurn",
        BlendMode::HardLight => "HardLight",
        BlendMode::SoftLight => "SoftLight",
        BlendMode::Difference => "Difference",
        BlendMode::Exclusion => "Exclusion",
        BlendMode::Hue => "Hue",
        BlendMode::Saturation => "Saturation",
        BlendMode::Color => "Color",
        BlendMode::Luminosity => "Luminosity",
    }
}

/// A gradient in a space of its own: a straight one goes from 0 to 1 on the horizontal axis, and a round one from its
/// focus to the circle with the radius 1 around the origin.
struct Gradient<'a> {
    base: &'a BaseGradient,
    /// Where it is in the memory.
    place: usize,
    /// The place and the radius of the inner circle, if it's a round one.
    focus: Option<[f32; 3]>,
    transform: Transform,
}

impl<'a> Gradient<'a> {
    fn new(paint: &'a Paint, transform: Transform) -> Option<Gradient<'a>> {
        let (base, place, own, focus): (&BaseGradient, _, _, _) = match paint {
            Paint::LinearGradient(gradient) => {
                let (x, y) = (gradient.x2() - gradient.x1(), gradient.y2() - gradient.y1());
                let own = Transform::from_row(x, y, -y, x, gradient.x1(), gradient.y1());
                (gradient, Arc::as_ptr(gradient) as usize, own, None)
            }
            Paint::RadialGradient(gradient) => {
                let radius = gradient.r().get();
                let own = Transform::from_row(radius, 0.0, 0.0, radius, gradient.cx(), gradient.cy());
                let focus = [gradient.fx() - gradient.cx(), gradient.fy() - gradient.cy(), gradient.fr().get()];
                (gradient, Arc::as_ptr(gradient) as usize, own, Some(focus.map(|part| part / radius)))
            }
            Paint::Color(_) | Paint::Pattern(_) => return None,
        };
        let transform = transform.pre_concat(base.transform()).pre_concat(own);
        transform.is_valid().then_some(Gradient { base, place, focus, transform })
    }

    /// From where to where the gradient has to be drawn to reach every part of an area. If it's repeated, that is a whole
    /// number of times, and `most` of them at most.
    fn range(&self, area: Area, most: f32) -> Option<[f32; 2]> {
        if self.base.spread_method() == SpreadMethod::Pad {
            // Chrome takes 256 samples and stops one before the end, so the last colour has to begin a little earlier.
            let is_late = |stop: &usvg::Stop| stop.offset().get() < 0.75;
            let is_simple = self.base.stops().iter().rev().nth(1).is_none_or(is_late);
            return Some([0.0, if is_simple { 1.0 } else { 1.0 + 1.0 / 64.0 }]);
        }
        let [from, to] = match self.focus {
            None => {
                let [left, _, right, _] = seen_from(self.transform, area)?;
                [left, right]
            }
            Some([x, y, radius]) => {
                // The circles grow more slowly on the side where the focus is.
                let far = corners(self.transform, area)?.map(|corner| corner.x.hypot(corner.y));
                let far = far.into_iter().fold(0.0, f32::max);
                let growth = 1.0 - radius - x.hypot(y);
                [0.0, if growth > 0.0 { 1.0 + (far - 1.0).max(0.0) / growth } else { 1.0 }]
            }
        };
        let middle = ((from + to) / 2.0).round();
        let half = (most / 2.0).floor();
        let from = from.floor().max(middle - half);
        let to = to.ceil().min(middle + half).max(from + 1.0);
        // Numbers can be so large that 1 more is the same.
        (from.is_finite() && to.is_finite() && from < to).then_some([from, to])
    }

    fn coordinates(&self, [from, to]: [f32; 2]) -> Vec<Object> {
        let numbers = match self.focus {
            None => vec![from, 0.0, to, 0.0],
            Some([x, y, radius]) => {
                let circle = |at: f32| [x * (1.0 - at), y * (1.0 - at), radius + (1.0 - radius) * at];
                [circle(from), circle(to)].concat()
            }
        };
        numbers.into_iter().map(|number| Object::Real(factor(number))).collect()
    }
}

/// The function that gives the colour for every place in a gradient, from 0 to 1.
fn blend(stops: &[(f32, Vec<f32>)]) -> Option<Dictionary> {
    // Two stops at the same place are a sharp edge. Then they are only a tiny bit apart.
    let place = |at: f32| (f64::from(at) * 100_000.0).round() / 100_000.0;
    let mut all: Vec<(f64, &Vec<f32>)> = stops.iter().map(|(at, color)| (place(*at), color)).collect();
    all.insert(0, (0.0, all.first()?.1));
    all.push((1.0, all.last()?.1));
    let step = |from: &[f32], to: &[f32]| {
        let color = |color: &[f32]| Object::from(color.iter().copied().map(real).collect::<Vec<_>>());
        dict([
            ("FunctionType", 2.into()),
            ("Domain", vec![0.into(), 1.into()].into()),
            ("C0", color(from)),
            ("C1", color(to)),
            ("N", 1.into()),
        ])
    };
    let steps: Vec<(f64, Dictionary)> = all
        .windows(2)
        .filter(|pair| pair[0].0 < pair[1].0)
        .map(|pair| (pair[0].0, step(pair[0].1, pair[1].1)))
        .collect();
    if steps.len() == 1 {
        return steps.into_iter().next().map(|(_, step)| step);
    }
    let bounds: Vec<Object> = steps.iter().skip(1).map(|(at, _)| Object::Real(*at)).collect();
    let encode: Vec<Object> = steps.iter().flat_map(|_| [0.into(), 1.into()]).collect();
    let functions: Vec<Object> = steps.into_iter().map(|(_, step)| step.into()).collect();
    Some(dict([
        ("FunctionType", 3.into()),
        ("Domain", vec![0.into(), 1.into()].into()),
        ("Functions", functions.into()),
        ("Bounds", bounds.into()),
        ("Encode", encode.into()),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::{self, Typefaces};

    fn draw(content: &str) -> (Document, ObjectId) {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\">{content}</svg>");
        let (tree, _) = svg::read(svg.as_bytes(), &Typefaces::default()).unwrap();
        let mut doc = Document::with_version("1.7");
        let id = add(&mut doc, &tree);
        (doc, id)
    }

    /// The operators of a form on one line.
    fn operators(doc: &Document, id: ObjectId) -> String {
        let content = doc.get_object(id).unwrap().as_stream().unwrap().decompressed_content().unwrap();
        String::from_utf8(content).unwrap().split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn drawn(content: &str) -> String {
        let (doc, id) = draw(content);
        operators(&doc, id)
    }

    /// All dictionaries with this entry, also those of streams, but not what is inside of others.
    fn with<'a>(doc: &'a Document, key: &str) -> Vec<&'a Dictionary> {
        let entries = |object: &'a Object| object.as_dict().or(object.as_stream().map(|stream| &stream.dict)).ok();
        doc.objects.values().filter_map(entries).filter(|dict| dict.has(key.as_bytes())).collect()
    }

    fn numbers(dict: &Dictionary, key: &str) -> Vec<f32> {
        let numbers = dict.get(key.as_bytes()).unwrap().as_array().unwrap();
        numbers.iter().map(|number| number.as_float().unwrap()).collect()
    }

    const BLUE: &str = "stroke=\"#00f\" stroke-width=\"2\"";
    const FADING: &str = "<linearGradient id=\"g\"><stop stop-color=\"#f00\"/>\
                          <stop offset=\"1\" stop-color=\"#00f\" stop-opacity=\"0\"/></linearGradient>";

    #[test]
    fn writes_final_coordinates() {
        let (doc, id) =
            draw("<g transform=\"translate(10 20) scale(2)\"><rect width=\"10\" height=\"5\" fill=\"#f00\"/></g>");
        assert_eq!(operators(&doc, id), "1 0 0 rg 100 200 m 300 200 l 300 300 l 100 300 l h f");
        let form = with(&doc, "Matrix")[0];
        assert_eq!(numbers(form, "BBox"), [0.0, 0.0, 1000.0, 1000.0]);
        assert_eq!(numbers(form, "Matrix"), [0.001, 0.0, 0.0, -0.001, 0.0, 1.0]);

        let line = |attributes: &str| drawn(&format!("<path d=\"M10 10h20\" {BLUE} {attributes}/>"));
        assert_eq!(line(""), "q 0 0 1 RG 20 w 4 M 100 100 m 300 100 l S Q");
        let dashes = line("stroke-linecap=\"round\" stroke-dasharray=\"4 2\"");
        assert_eq!(dashes, "q 0 0 1 RG 20 w 1 J 4 M [40 20 ] 0 d 100 100 m 300 100 l S Q");
        // PDFs could only write these with a transformation, or not at all.
        let edges = "0 0 1 rg 100 270 m 300 270 l 300 330 l 100 330 l 100 270 l h f";
        assert_eq!(line("transform=\"scale(1 3)\""), edges);
        let dot = drawn(&format!("<path d=\"M10 10h0\" {BLUE} stroke-linecap=\"round\"/>"));
        assert!(dot.starts_with("0 0 1 rg ") && dot.ends_with(" h f"), "{dot}");
        assert_eq!(drawn("<path d=\"M10 10h20\" stroke=\"#00f\" stroke-width=\"0\"/>"), "");
    }

    #[test]
    fn mixes_overlapping_shapes_before_they_get_transparent() {
        let square = "<rect width=\"10\" height=\"10\"/>";
        let (doc, id) = draw(&format!("<g opacity=\"0.5\">{square}</g>"));
        assert_eq!(doc.objects.len(), 1);
        assert!(operators(&doc, id).starts_with("q /E1 gs 0 0 0 rg "));
        let (doc, id) = draw(&format!("<g opacity=\"0.5\">{square}{square}</g>"));
        assert_eq!(operators(&doc, id), "q /E1 gs /X1 Do Q");
        assert_eq!(with(&doc, "Group").len(), 1);
    }

    #[test]
    fn paints_gradients_and_patterns() {
        let gradient = FADING.replace(" stop-opacity=\"0\"", "");
        let shape = "<rect width=\"10\" height=\"5\" fill=\"url(#g)\"/>";
        let (doc, id) = draw(&format!("{gradient}{shape}"));
        assert!(operators(&doc, id).starts_with("/Pattern cs /P1 scn 0 0 m "));
        assert_eq!(numbers(with(&doc, "PatternType")[0], "Matrix"), [100.0, 0.0, 0.0, 50.0, 0.0, 0.0]);
        assert_eq!(numbers(with(&doc, "ShadingType")[0], "Coords"), [0.0, 0.0, 1.0, 0.0]);
        let for_all = gradient.replace("id=", "gradientUnits=\"userSpaceOnUse\" x2=\"9\" id=");
        assert_eq!(with(&draw(&format!("{for_all}{shape}{shape}")).0, "ShadingType").len(), 1);
        let (doc, id) = draw(&format!("{FADING}{shape}"));
        assert!(operators(&doc, id).starts_with("q /E1 gs /Pattern cs /P1 scn "));
        assert_eq!((with(&doc, "ShadingType").len(), with(&doc, "Group").len()), (2, 1));

        let pattern = |content: &str| {
            let tile = "<pattern id=\"p\" width=\"5\" height=\"5\" patternUnits=\"userSpaceOnUse\">";
            draw(&format!("{gradient}{tile}{content}</pattern><rect width=\"10\" height=\"5\" fill=\"url(#p)\"/>"))
        };
        let (doc, id) = pattern("<rect width=\"3\" height=\"3\"/>");
        assert!(operators(&doc, id).starts_with("/Pattern cs /P1 scn "));
        assert_eq!(numbers(with(&doc, "XStep")[0], "BBox"), [0.0, 0.0, 50.0, 50.0]);
        // Chrome would put the gradient in the wrong place.
        let (doc, id) = pattern("<rect width=\"3\" height=\"3\" fill=\"url(#g)\"/>");
        assert!(with(&doc, "XStep").is_empty());
        assert!(operators(&doc, id).contains(" h W n /X1 Do q 1 0 0 1 50 0 cm /X1 Do Q "));
    }

    #[test]
    fn cuts_shapes() {
        let clip =
            "<clipPath id=\"c\"><circle r=\"3\"/></clipPath><mask id=\"m\"><circle r=\"3\" fill=\"#fff\"/></mask>";
        let cut = |by: &str| draw(&format!("{clip}<rect width=\"10\" height=\"5\" {by}/>"));
        let (doc, id) = cut("clip-path=\"url(#c)\"");
        assert!(operators(&doc, id).contains(" h W n 0 0 0 rg 0 0 m 100 0 l "));
        assert_eq!(doc.objects.len(), 1);
        let (doc, id) = cut("mask=\"url(#m)\"");
        assert_eq!(operators(&doc, id), "q /E1 gs /X1 Do Q");
        assert_eq!(with(&doc, "Group").len(), 2);
    }

    /// Otherwise a file with a few lines could keep the program busy for years, or stop it.
    #[test]
    fn leaves_out_what_would_take_forever() {
        // A line with a million dashes looks as if it had none, and they can't all become nothing.
        let line = |look: &str| drawn(&format!("<path d=\"M10 10h20\" {BLUE} {look}/>"));
        assert!(line("stroke-dasharray=\"2e-4\"").contains(" [0.002 0.002 ] 0 d "));
        for dashes in ["2e-5", "1e-30"] {
            assert_eq!(line(&format!("stroke-dasharray=\"{dashes}\"")), line(""), "{dashes}");
        }
        // If the edge of a line would have too many parts, it's written as a line, which is only about right.
        let uneven = |dashes: &str| line(&format!("transform=\"scale(1 3)\" stroke-dasharray=\"{dashes}\""));
        assert!(uneven("1e-2").starts_with("0 0 1 rg 100 270 m 100.1 270 l "));
        assert_eq!(uneven("1e-30"), "q 0 0 1 RG 34.641 w 4 M 100 300 m 300 300 l S Q");
        let gradient = FADING.replace(" stop-opacity=\"0\"", "");
        for (look, color) in [
            ("stroke=\"#00f\" transform=\"scale(1 3)\"", "0 0 1 RG 34.641 w"),
            ("stroke=\"url(#g)\"", "/Pattern CS /P1 SCN 20 w"),
        ] {
            let curves = |count: usize| {
                let curves = "c1 1 2 -1 3 0c-1 1 -2 -1 -3 0".repeat(count);
                drawn(&format!("{gradient}<path d=\"M10 10{curves}\" fill=\"none\" stroke-width=\"2\" {look}/>"))
            };
            assert!(curves(5).ends_with(" h f"), "{look}");
            let many = curves(5000);
            assert!(many.starts_with(&format!("q {color} 4 M 100 ")) && many.ends_with(" c S Q"), "{look}");
        }

        // Patterns can have a million tiles.
        let tiles = |size: &str| {
            let tile = format!("<pattern id=\"p\" patternUnits=\"userSpaceOnUse\" width=\"{size}\" height=\"{size}\">");
            let inside = format!("<path d=\"M0 0h{size}v{size}z\" fill=\"url(#g)\"/></pattern>");
            drawn(&format!("{gradient}{tile}{inside}<path d=\"M0 0h90v90z\" fill=\"url(#p)\"/>"))
        };
        assert!(tiles("0.1").starts_with("/Pattern cs /P1 scn "));
        assert_eq!(["1e-3", "1e-30", "1e-38"].map(tiles), [""; 3]);

        // Gradients are repeated a thousand times, in the middle of the shape. All of them together can use up the budget.
        for kind in ["linear", "radial"] {
            let repeated = |length: &str, count: usize| {
                let place = format!("gradientUnits=\"userSpaceOnUse\" x2=\"{length}\" r=\"{length}\"");
                let stops = "<stop stop-color=\"#f00\"/><stop offset=\"1\" stop-color=\"#00f\"/>";
                let gradient =
                    |i| format!("<{kind}Gradient id=\"r{i}\" spreadMethod=\"repeat\" {place}>{stops}</{kind}Gradient>");
                let shape = |i| format!("<path d=\"M0 0h90v90z\" fill=\"url(#r{i})\"/>");
                let (doc, _) = draw(&(0..count).map(|i| gradient(i) + &shape(i)).collect::<String>());
                let ranges = with(&doc, "ShadingType").into_iter().map(|shading| numbers(shading, "Domain"));
                ranges.map(|range| range[1] - range[0]).collect::<Vec<_>>()
            };
            assert_eq!(repeated("1e-4", 1), [1000.0], "{kind}");
            assert!(repeated("1e-30", 1).is_empty(), "{kind}");
            let many = repeated("1e-4", 150);
            assert_eq!((many.len(), many.iter().sum()), (150, 100_050.0), "{kind}");
        }
    }

    #[test]
    fn contains_pictures_once() {
        const RED: &str =
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
        let image = format!("<image width=\"10\" height=\"10\" href=\"data:image/png;base64,{RED}\"/>");
        let (doc, id) = draw(&format!("{image}<g transform=\"translate(20)\">{image}</g>"));
        assert_eq!(operators(&doc, id), "q 100 0 0 -100 0 100 cm /X1 Do Q q 100 0 0 -100 200 100 cm /X1 Do Q");
        assert_eq!(with(&doc, "Width").len(), 1);
    }
}
