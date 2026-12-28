//! Draws pages for the screen, as SVG elements.
//!
//! How the features of PDF turn into those of SVG follows the crate `hayro-svg`.

use crate::content::{rects, uniform_scale};
use crate::document::{Paper, is_blank};
use crate::pictures::{MAX_PIXELS, Picture, combined, pixels, plain_jpeg, png, stencil};
use crate::write::decimals;
use hayro_font::hayro_cmap::BfString;
use hayro_interpret::color::AlphaColor;
use hayro_interpret::encode::EncodedShadingType;
use hayro_interpret::font::{Glyph, GlyphRun, OutlineGlyph, Type3Glyph};
use hayro_interpret::gradient::{SvgGradient, SvgGradientKind};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::content::TypedIter;
use hayro_interpret::hayro_syntax::object::Array;
use hayro_interpret::kurbo::{Affine, BezPath, Cap, Join, PathEl, Point, Rect, Shape};
use hayro_interpret::pattern::{Pattern, ShadingPattern, TilingPattern};
use hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, FillRule, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, MaskType, Paint, RasterImage, SoftMask, StrokeProps, interpret,
    interpret_page,
};
use serde::ser::{Serialize, SerializeSeq, Serializer};
use std::collections::HashMap;
use std::rc::Rc;

/// An SVG element. Names that start with a `$` are properties for its style, and `#` is the text in it. An `@` is the
/// start of the name of another element or picture. Something that is different for every page has to come before those.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub tag: &'static str,
    pub attributes: Vec<(&'static str, String)>,
    pub children: Vec<Node>,
}

/// What a page looks like.
#[derive(Default)]
pub struct Drawing {
    /// Everything on the page, from the back to the front.
    pub pieces: Vec<Vec<Node>>,
    /// Images, gradients and so on that the pieces refer to.
    pub definitions: Vec<Node>,
    /// The files of `image` elements. The first one is called `@image0`.
    pub pictures: Vec<Picture>,
}

/// Paths with more elements than this are drawings, not lines or boxes.
const FEW: usize = 400;

/// The colour of the area that stands for an image with too many pixels.
const TOO_LARGE: &str = "#d9d9d9";

/// Pages where more than this is drawn can't be shown. In damaged files, drawings can contain themselves.
const MAX_STEPS: usize = 200_000;

/// Draws a page of a PDF. If this crate has written it in pieces, each of them can be moved.
pub fn draw(pdf: &Pdf, index: usize, settings: &InterpreterSettings) -> Drawing {
    let Some(page) = pdf.pages().get(index) else { return Drawing::default() };
    let paper = Paper::new(page);
    let [width, height] = paper.size;
    let upside_down = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, height]);
    let area = Rect::new(0.0, 0.0, width, height);
    let cache = InterpreterCache::new();
    let mut context = Context::new(upside_down * paper.matrix, area, &cache, pdf.xref(), settings.clone());
    let mut canvas = Canvas::new(paper.size);
    let starts: Vec<usize> = page.raw().get::<Array>(b"Pieces").unwrap_or_default().iter::<usize>().collect();
    if starts.is_empty() {
        interpret_page(page, &mut context, &mut canvas);
        canvas.finish_piece();
    }
    let content = page.page_stream().unwrap_or_default();
    for piece in starts.windows(2) {
        let instructions = content.get(piece[0]..piece[1]).unwrap_or_default();
        interpret(TypedIter::new(instructions), page.resources(), &mut context, &mut canvas);
        canvas.finish_piece();
    }
    canvas.drawing
}

struct Canvas {
    size: [f64; 2],
    drawing: Drawing,
    /// Elements that are being put together. The first is only there to hold the others.
    open: Vec<Node>,
    /// The names of what cuts off everything at the moment, each including the ones before.
    clips: Vec<Option<String>>,
    /// The names of definitions and pictures by what they are.
    known: HashMap<String, String>,
    images: HashMap<u128, Option<(String, [u32; 2])>>,
    outlines: HashMap<(u128, [i32; 4]), Rc<str>>,
    /// Whether this draws on the page, and not something that is repeated or used in another way.
    is_on_page: bool,
    /// How much it has drawn so far.
    steps: usize,
}

impl Canvas {
    fn new(size: [f64; 2]) -> Self {
        Canvas {
            size,
            drawing: Drawing::default(),
            open: vec![Node::new("g")],
            clips: Vec::new(),
            known: HashMap::new(),
            images: HashMap::new(),
            outlines: HashMap::new(),
            is_on_page: true,
            steps: 0,
        }
    }

    /// There's no other way to stop the interpreter than to stop everything. The editor can go on after that.
    fn count_step(&mut self) {
        self.steps += 1;
        assert!(self.steps <= MAX_STEPS, "There's too much on this page to show it.");
    }

    /// Everything since the last time becomes a piece.
    fn finish_piece(&mut self) {
        while self.open.len() > 1 {
            self.pop_group();
        }
        self.clips.clear();
        self.drawing.pieces.push(std::mem::take(&mut self.open[0].children));
    }

    fn siblings(&mut self) -> &mut Vec<Node> {
        &mut self.open.last_mut().expect("something is always open").children
    }

    fn pop_group(&mut self) {
        if self.open.len() > 1
            && let Some(group) = self.open.pop()
        {
            if group.attributes.is_empty() {
                self.siblings().extend(group.children);
            } else if !group.children.is_empty() {
                self.siblings().push(group);
            }
        }
    }

    /// The name of a definition. It's only made if there isn't an equal one yet.
    fn define(&mut self, letter: char, key: String, make: impl FnOnce(&mut Self) -> Node) -> String {
        if let Some(name) = self.known.get(&key) {
            return name.clone();
        }
        let name = format!("@{letter}{}", self.known.len());
        self.known.insert(key, name.clone());
        let mut node = make(self);
        node.attributes.insert(0, ("id", name.clone()));
        self.drawing.definitions.push(node);
        name
    }

    /// What `draw` draws, in a list of its own.
    fn separately(&mut self, draw: impl FnOnce(&mut Self)) -> Vec<Node> {
        let open = std::mem::replace(&mut self.open, vec![Node::new("g")]);
        let clips = std::mem::take(&mut self.clips);
        let was_on_page = std::mem::replace(&mut self.is_on_page, false);
        draw(self);
        while self.open.len() > 1 {
            self.pop_group();
        }
        self.is_on_page = was_on_page;
        self.clips = clips;
        std::mem::replace(&mut self.open, open).swap_remove(0).children
    }

    /// Adds an element, with what cuts it off, its mask, and the way it mixes with what's below.
    fn add(&mut self, node: Node, mask: Option<SoftMask<'_>>, blend: BlendMode) {
        let group = self.group(1.0, mask, blend);
        let siblings = self.siblings();
        if group.attributes.is_empty() {
            siblings.push(node);
        } else if blend == BlendMode::Normal
            && let Some(last) = siblings.last_mut()
            && last.tag == "g"
            && last.attributes == group.attributes
        {
            // Neighbours that are cut off in the same way share a group.
            last.children.push(node);
        } else {
            siblings.push(Node { children: vec![node], ..group });
        }
    }

    fn group(&mut self, opacity: f32, mask: Option<SoftMask<'_>>, blend: BlendMode) -> Node {
        self.count_step();
        let mut group = Node::new("g");
        if let Some(Some(clip)) = self.clips.last() {
            group.set("clip-path", format!("url(#{clip})"));
        }
        if let Some(mask) = mask {
            let mask = self.mask(&mask);
            group.set("mask", format!("url(#{mask})"));
        }
        if opacity < 1.0 {
            group.set("opacity", decimals(f64::from(opacity), 4));
        }
        if let Some(name) = blend_name(blend) {
            group.set("$mix-blend-mode", name);
        }
        group
    }

    fn mask(&mut self, mask: &SoftMask<'_>) -> String {
        let key = format!("mask {:x}", mask.cache_key());
        self.define('m', key, |canvas| {
            let [width, height] = canvas.size;
            // What is masked can be moved, so there's something around the page too.
            let area = Rect::new(-width, -height, width * 2.0, height * 2.0);
            let mut drawn = canvas.separately(|canvas| mask.interpret(canvas));
            let background = mask.background_color().to_rgba().to_rgba8();
            if background != AlphaColor::BLACK.to_rgba8() {
                let behind = Node::new("path").with("d", path_data(&area.to_path(0.1)));
                drawn.insert(0, behind.with("fill", color(background)));
            }
            let is_light = mask.mask_type() == MaskType::Luminosity;
            let mut node = placed(Node::new("mask").with("maskUnits", "userSpaceOnUse"), area);
            if let Some(function) = mask.transfer_function() {
                // How much shows for each level.
                let mut levels: Vec<u8> = (0..=255).collect();
                function.apply_to(&mut levels);
                let levels: Vec<String> = levels.iter().map(|level| decimals(f64::from(*level) / 255.0, 4)).collect();
                let levels = levels.join(" ");
                let filter = canvas.define('f', format!("filter {is_light} {levels}"), |_| {
                    let mut filter = placed(Node::new("filter").with("filterUnits", "userSpaceOnUse"), area);
                    if is_light {
                        filter.children.push(Node::new("feColorMatrix").with("type", "luminanceToAlpha"));
                    }
                    let table = Node::new("feFuncA").with("type", "table").with("tableValues", levels);
                    filter.children.push(Node { children: vec![table], ..Node::new("feComponentTransfer") });
                    filter
                });
                node.set("mask-type", "alpha");
                let group = Node::new("g").with("filter", format!("url(#{filter})"));
                drawn = vec![Node { children: drawn, ..group }];
            } else if !is_light {
                node.set("mask-type", "alpha");
            }
            Node { children: drawn, ..node }
        })
    }

    /// Sets the colour or pattern for areas or lines. `area` is what gets painted, in the space of the page, and
    /// `matrix` leads there from the space of the element.
    fn paint(&mut self, node: &mut Node, paint: &Paint<'_>, area: Rect, matrix: Affine, is_stroke: bool) {
        let (value, opacity) = match paint {
            Paint::Color(value) => {
                let value = value.to_rgba().to_rgba8();
                (color(value), f64::from(value[3]) / 255.0)
            }
            Paint::Pattern(pattern) => match &**pattern {
                Pattern::Shading(shading) => (format!("url(#{})", self.shading(shading, area, matrix)), 1.0),
                Pattern::Tiling(tiling) => {
                    (format!("url(#{})", self.tiling(tiling, matrix)), f64::from(tiling.opacity))
                }
            },
        };
        let [paint, opacity_name] = if is_stroke { ["stroke", "stroke-opacity"] } else { ["fill", "fill-opacity"] };
        node.set(paint, value);
        if opacity < 1.0 {
            node.set(opacity_name, decimals(opacity, 4));
        }
    }

    fn shading(&mut self, shading: &ShadingPattern, area: Rect, matrix: Affine) -> String {
        let inverse = matrix.inverse();
        let encoded = shading.encode();
        if let EncodedShadingType::RadialAxial(gradient) = &encoded.shading_type
            && let Some(gradient) = gradient.as_svg_gradient(&encoded, 0.01)
            && shading.shading.clip_path.is_none()
        {
            let node = gradient_node(&gradient, inverse);
            return self.define('n', format!("{node:?}"), |_| node);
        }
        // Everything else becomes an image, which only has to cover what shows.
        let [width, height] = self.size;
        let area = if self.is_on_page { area.intersect(Rect::new(0.0, 0.0, width, height)) } else { area };
        let area = Rect::new(area.x0.floor(), area.y0.floor(), area.x1.ceil(), area.y1.ceil());
        let key = format!("shading {:x} {area:?} {:?}", shading.cache_key(), matrix.as_coeffs());
        self.define('s', key, |canvas| {
            let node = placed(Node::new("pattern").with("patternUnits", "userSpaceOnUse"), area);
            let mut node = node.with("patternTransform", matrix_data(inverse));
            node.set("viewBox", format!("{} {} {} {}", area.x0, area.y0, area.width(), area.height()));
            let is_sensible = area.width() >= 1.0 && area.height() >= 1.0 && area.area() < 4e6;
            if is_sensible {
                let scale = if area.area() < 250_000.0 { 2.0 } else { 1.0 };
                let texture = encoded.render_texture(area, scale);
                let size = [texture.width, texture.height];
                canvas.drawing.pictures.push(png(size, png::ColorType::Rgba, &texture.data));
                let name = format!("@image{}", canvas.drawing.pictures.len() - 1);
                let image = image_node(&name, size, texture.transform);
                node.children.push(match &shading.shading.clip_path {
                    Some(path) => {
                        let clip = canvas.clip(path, FillRule::NonZero, None);
                        Node { children: vec![image], ..Node::new("g").with("clip-path", format!("url(#{clip})")) }
                    }
                    None => image,
                });
            }
            node
        })
    }

    fn tiling(&mut self, tiling: &TilingPattern<'_>, matrix: Affine) -> String {
        let key = format!("tiling {:x} {:?}", tiling.cache_key(), matrix.as_coeffs());
        self.define('t', key, |canvas| {
            let corner = tiling.bbox.origin().to_vec2();
            let size = Rect::new(0.0, 0.0, tiling.x_step.abs().into(), tiling.y_step.abs().into());
            let node = placed(Node::new("pattern").with("patternUnits", "userSpaceOnUse"), size);
            let place = matrix.inverse() * tiling.matrix * Affine::translate(corner);
            let children = canvas.separately(|canvas| {
                tiling.interpret(canvas, Affine::translate(-corner));
            });
            Node { children, ..node.with("patternTransform", matrix_data(place)) }
        })
    }

    /// The name of a path that cuts something off, which also cuts off what `parent` does.
    fn clip(&mut self, path: &BezPath, rule: FillRule, parent: Option<&String>) -> String {
        let shape = path_data(path);
        let key = format!("clip {parent:?} {rule:?} {shape}");
        self.define('c', key, |_| {
            let mut clip = Node::new("clipPath");
            if let Some(parent) = parent {
                clip.set("clip-path", format!("url(#{parent})"));
            }
            let mut path = Node::new("path").with("d", shape);
            if rule == FillRule::EvenOdd {
                path.set("clip-rule", "evenodd");
            }
            Node { children: vec![path], ..clip }
        })
    }

    /// The file of an image, and its size in pixels. `matrix` leads from the pixels to the page.
    fn image(&mut self, raster: &RasterImage<'_>, matrix: Affine) -> Option<(String, [u32; 2])> {
        if let Some(known) = self.images.get(&raster.cache_key()) {
            return known.clone();
        }
        let size = [raster.width(), raster.height()];
        let picture = match plain_jpeg(raster.stream()) {
            Some(data) => Some((Picture { kind: "image/jpeg", data }, size)),
            None => {
                // Four times the detail of a page at its real size is more than anyone sees.
                let [a, b, c, d, ..] = matrix.as_coeffs();
                let enough = |scale: f64, pixels: u32| (scale * f64::from(pixels) * 4.0).clamp(1.0, 1e5) as u32;
                let enough = (enough(a.hypot(b), size[0]), enough(c.hypot(d), size[1]));
                let mut picture = None;
                raster.with_rgba(|data, alpha| picture = combined(data, alpha), Some(enough));
                picture
            }
        };
        let entry = picture.map(|(picture, size)| {
            self.drawing.pictures.push(picture);
            (format!("@image{}", self.drawing.pictures.len() - 1), size)
        });
        self.images.insert(raster.cache_key(), entry.clone());
        entry
    }

    /// The outline of a letter relative to where it starts, in thousandths of an em.
    fn outline(&mut self, glyph: &OutlineGlyph, change: Affine) -> Rc<str> {
        let [a, b, c, d, ..] = change.as_coeffs();
        let key = (glyph.identifier().glyph_key(), [a, b, c, d].map(|value| (value * 10_000.0).round() as i32));
        let make = || relative(&(Affine::new([a, b, c, d, 0.0, 0.0]) * glyph.outline())).into();
        self.outlines.entry(key).or_insert_with(make).clone()
    }

    fn letter_shape(&mut self, shape: LetterShape, props: &DrawProps<'_>, mode: &DrawMode) {
        let LetterShape { matrix, path, area } = shape;
        if path.is_empty() {
            return;
        }
        let mut node = Node::new("path").with("d", path).with("transform", matrix_data(matrix));
        let scale = (props.transform.determinant() / matrix.determinant()).abs().sqrt();
        match mode {
            DrawMode::Fill(_) => self.paint(&mut node, &props.paint, area, matrix, false),
            DrawMode::Stroke(stroke) => {
                node.set("fill", "none");
                self.paint(&mut node, &props.paint, area, matrix, true);
                set_stroke(&mut node, stroke, scale);
            }
            DrawMode::FillAndStroke(_, stroke) => {
                self.paint(&mut node, &props.paint, area, matrix, false);
                self.paint(&mut node, &props.paint, area, matrix, true);
                set_stroke(&mut node, stroke, scale);
            }
            DrawMode::Invisible => return,
        }
        self.add(node, props.soft_mask.clone(), props.blend_mode);
    }

    /// Draws a letter that is a small drawing of its own.
    fn drawn_letter<'a>(&mut self, glyph: &Type3Glyph<'a>, transform: Affine, props: &DrawProps<'a>) {
        let [a, b, c, d, x, y] = transform.as_coeffs();
        let still = Affine::new([a, b, c, d, 0.0, 0.0]);
        let [pa, pb, pc, pd, px, py] = (props.transform * Affine::translate((x, y))).as_coeffs();
        let around = Affine::new([pa, pb, pc, pd, 0.0, 0.0]);
        let matrices = [still.as_coeffs(), around.as_coeffs()];
        let key = format!("letter {:x} {:x} {matrices:?}", glyph.cache_key(), props.paint.cache_key());
        let name = self.define('g', key, |canvas| {
            let children = canvas.separately(|canvas| glyph.interpret(canvas, around, still, &props.paint));
            Node { children, ..Node::new("g") }
        });
        let node = Node::new("use").with("href", format!("#{name}"));
        let node = node.with("x", decimals(px, 3)).with("y", decimals(py, 3));
        self.add(node, props.soft_mask.clone(), props.blend_mode);
    }
}

/// The text of a letter that has no outline because the file expects to find it on every computer, which is common for
/// Chinese, Japanese and Korean. The browser has to draw it.
fn missing_letter(glyph: &OutlineGlyph) -> Option<Node> {
    let text = match glyph.as_unicode()? {
        BfString::Char(char) => char.to_string(),
        BfString::String(text) => text,
    };
    let font = glyph.font_data();
    // Other fonts can have empty letters on purpose.
    let is_blank = font.as_ref().is_some_and(|font| is_blank(&font.data));
    let is_visible =
        |char: char| if is_blank { !char.is_whitespace() } else { char.is_alphanumeric() && char > '\u{250}' };
    if !text.chars().all(|char| is_visible(char) && !char.is_control()) {
        return None;
    }
    let family = match font {
        Some(font) if font.is_monospace => "monospace",
        Some(font) if font.is_serif => "serif",
        _ => "sans-serif",
    };
    Some(Node::new("text").with("#", text).with("font-size", "1000").with("font-family", family))
}

/// Letters of the same size, which become one element.
struct LetterShape {
    /// Leads to the page, without a position.
    matrix: Affine,
    path: String,
    area: Rect,
}

impl<'a> Device<'a> for Canvas {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        let stroke = match mode {
            DrawMode::Stroke(stroke) | DrawMode::FillAndStroke(_, stroke) => Some(stroke),
            DrawMode::Invisible => return,
            DrawMode::Fill(_) => None,
        };
        // Lines that are wider in one direction than in the other need the space that they come from.
        let (matrix, path, scale) = match (stroke, uniform_scale(props.transform)) {
            (Some(_), None) => (props.transform, path.clone(), 1.0),
            (_, scale) => (Affine::IDENTITY, props.transform * path, scale.unwrap_or(1.0)),
        };
        if let (DrawMode::Fill(_), Some(line), Paint::Color(value)) = (mode, thin_line(&path), &props.paint) {
            let value = value.to_rgba().to_rgba8();
            let mut node = Node::new("path").with("d", line.path).with("fill", "none").with("stroke", color(value));
            if value[3] < 255 {
                node.set("stroke-opacity", decimals(f64::from(value[3]) / 255.0, 4));
            }
            set_width(&mut node, line.width);
            return self.add(node, props.soft_mask, props.blend_mode);
        }
        let mut node = Node::new("path").with("d", path_data(&path));
        if matrix != Affine::IDENTITY {
            node.set("transform", matrix_data(matrix));
        }
        let around = stroke.map_or(0.0, |stroke| f64::from(stroke.line_width) * scale);
        let area = matrix.transform_rect_bbox(path.bounding_box().inflate(around, around));
        if let DrawMode::Fill(rule) | DrawMode::FillAndStroke(rule, _) = mode {
            self.paint(&mut node, &props.paint, area, matrix, false);
            if *rule == FillRule::EvenOdd {
                node.set("fill-rule", "evenodd");
            }
        } else {
            node.set("fill", "none");
        }
        if let Some(stroke) = stroke {
            self.paint(&mut node, &props.paint, area, matrix, true);
            set_stroke(&mut node, stroke, scale);
            if matrix == Affine::IDENTITY {
                set_width(&mut node, f64::from(stroke.line_width) * scale);
            }
        }
        self.add(node, props.soft_mask, props.blend_mode);
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        self.count_step();
        let parent = self.clips.last().cloned().flatten();
        let [width, height] = self.size;
        let has_all = |rect: &Rect| rect.x0 <= 0.0 && rect.y0 <= 0.0 && rect.x1 >= width && rect.y1 >= height;
        let is_needless =
            self.is_on_page && rects(&clip.path).is_some_and(|rects| rects.len() == 1 && has_all(&rects[0]));
        let clip = if is_needless { parent } else { Some(self.clip(&clip.path, clip.fill, parent.as_ref())) };
        self.clips.push(clip);
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend: BlendMode,
        isolated: bool,
        _: bool,
    ) {
        let mut group = self.group(opacity, mask, blend);
        if isolated && group.attributes.is_empty() {
            group.set("$isolation", "isolate");
        }
        self.open.push(group);
        // The group is cut off as a whole.
        self.clips.push(None);
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        if matches!(mode, DrawMode::Invisible) {
            return;
        }
        let mut shape: Option<LetterShape> = None;
        let mut missing = Vec::new();
        for glyph in run.glyphs() {
            let matrix = props.transform * glyph.transform();
            let outline = match &**glyph {
                Glyph::Outline(outline) => outline,
                Glyph::Type3(drawn) => {
                    if let Some(shape) = shape.take() {
                        self.letter_shape(shape, &props, mode);
                    }
                    self.drawn_letter(drawn, glyph.transform(), &props);
                    continue;
                }
            };
            if matrix.determinant().abs() < 1e-14 {
                continue;
            }
            let shape = shape.get_or_insert_with(|| {
                let [a, b, c, d, ..] = matrix.as_coeffs();
                LetterShape { matrix: Affine::new([a, b, c, d, 0.0, 0.0]), path: String::new(), area: Rect::ZERO }
            });
            let change = shape.matrix.inverse() * matrix;
            let drawn = self.outline(outline, change);
            if drawn.is_empty() {
                missing.extend(missing_letter(outline).map(|letter| (matrix, letter)));
                continue;
            }
            shape.path.push('M');
            push_tenths(&mut shape.path, tenths(change.as_coeffs()[4]));
            push_tenths(&mut shape.path, tenths(change.as_coeffs()[5]));
            shape.path.push_str(&drawn);
            let around = matrix.transform_rect_bbox(Rect::new(-500.0, -500.0, 1500.0, 1500.0));
            shape.area = if shape.area.area() > 0.0 { shape.area.union(around) } else { around };
        }
        if let Some(shape) = shape {
            self.letter_shape(shape, &props, mode);
        }
        for (matrix, mut node) in missing {
            let place = matrix * Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 0.0]);
            node.set("transform", matrix_data(place));
            self.paint(&mut node, &props.paint, Rect::ZERO, matrix, false);
            self.add(node, props.soft_mask.clone(), props.blend_mode);
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        // Leads from the pixels that the file names to the page.
        let matrix = props.transform;
        let named = [f64::from(image.width()), f64::from(image.height())];
        let place = |[width, height]: [u32; 2]| {
            matrix * Affine::scale_non_uniform(named[0] / f64::from(width), named[1] / f64::from(height))
        };
        let is_shown = match &image {
            // Browsers open JPEG files themselves.
            Image::Raster(image) => pixels(image.stream()) <= MAX_PIXELS || plain_jpeg(image.stream()).is_some(),
            Image::Stencil(image) => pixels(image.stream()) <= MAX_PIXELS,
        };
        let node = match image {
            _ if !is_shown => {
                let area = matrix * Rect::new(0.0, 0.0, named[0], named[1]).to_path(0.1);
                Some(Node::new("path").with("d", path_data(&area)).with("fill", TOO_LARGE))
            }
            Image::Raster(raster) => {
                self.image(&raster, matrix).map(|(name, size)| image_node(&name, size, place(size)))
            }
            Image::Stencil(image) => {
                let mut node = None;
                let key = image.cache_key();
                image.with_stencil(
                    |data, paint| {
                        let size = [data.width, data.height];
                        let paint_color = match paint {
                            Paint::Color(value) => value.to_rgba().to_rgba8(),
                            Paint::Pattern(_) => [255; 4],
                        };
                        let key = format!("stencil {key:x} {paint_color:?}");
                        let name = self.known.get(&key).cloned().unwrap_or_else(|| {
                            self.drawing.pictures.push(stencil(&data, paint_color));
                            let name = format!("@image{}", self.drawing.pictures.len() - 1);
                            self.known.insert(key, name.clone());
                            name
                        });
                        let image = image_node(&name, size, place(size));
                        if matches!(paint, Paint::Color(_)) {
                            node = Some(image);
                            return;
                        }
                        // The pattern shows through the image.
                        let area = Rect::new(0.0, 0.0, named[0], named[1]).to_path(0.1);
                        let shape = matrix * area;
                        let bounds = shape.bounding_box();
                        let mask = self.define('m', format!("stencil mask {image:?}"), |_| {
                            let mask = placed(Node::new("mask").with("maskUnits", "userSpaceOnUse"), bounds);
                            Node { children: vec![image], ..mask }
                        });
                        let mut filled = Node::new("path").with("d", path_data(&shape));
                        self.paint(&mut filled, paint, bounds, Affine::IDENTITY, false);
                        let group = Node::new("g").with("mask", format!("url(#{mask})"));
                        node = Some(Node { children: vec![filled], ..group });
                    },
                    None,
                );
                node
            }
        };
        if let Some(node) = node {
            self.add(node, props.soft_mask, props.blend_mode);
        }
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn pop_transparency_group(&mut self) {
        self.clips.pop();
        self.pop_group();
    }
}

impl Node {
    fn new(tag: &'static str) -> Self {
        Node { tag, attributes: Vec::new(), children: Vec::new() }
    }

    fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.set(name, value);
        self
    }

    fn set(&mut self, name: &'static str, value: impl Into<String>) {
        self.attributes.push((name, value.into()));
    }
}

/// A list: the tag, the attributes, and then the elements inside.
impl Serialize for Node {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Attributes<'n>(&'n [(&'static str, String)]);
        impl Serialize for Attributes<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_map(self.0.iter().map(|(name, value)| (name, value)))
            }
        }
        let mut list = serializer.serialize_seq(Some(self.children.len() + 2))?;
        list.serialize_element(self.tag)?;
        list.serialize_element(&Attributes(&self.attributes))?;
        for child in &self.children {
            list.serialize_element(child)?;
        }
        list.end()
    }
}

fn placed(node: Node, area: Rect) -> Node {
    node.with("x", decimals(area.x0, 4))
        .with("y", decimals(area.y0, 4))
        .with("width", decimals(area.width(), 4))
        .with("height", decimals(area.height(), 4))
}

fn image_node(name: &str, [width, height]: [u32; 2], matrix: Affine) -> Node {
    let node =
        Node::new("image").with("href", name).with("width", width.to_string()).with("height", height.to_string());
    let node = node.with("preserveAspectRatio", "none").with("transform", matrix_data(matrix));
    // Codes and other small images have to stay sharp when they are drawn large.
    let [a, b, c, d, ..] = matrix.as_coeffs();
    if a.hypot(b) > 1.5 && c.hypot(d) > 1.5 { node.with("image-rendering", "pixelated") } else { node }
}

fn gradient_node(gradient: &SvgGradient, matrix: Affine) -> Node {
    let point =
        |node: Node, [x, y]: [&'static str; 2], at: Point| node.with(x, decimals(at.x, 6)).with(y, decimals(at.y, 6));
    let node = match &gradient.kind {
        SvgGradientKind::Linear { start, end } => {
            point(point(Node::new("linearGradient"), ["x1", "y1"], *start), ["x2", "y2"], *end)
        }
        SvgGradientKind::Radial { start_center, start_radius, end_center, end_radius } => {
            let node = point(Node::new("radialGradient"), ["fx", "fy"], *start_center);
            let node = node.with("fr", decimals(f64::from(*start_radius), 6));
            point(node, ["cx", "cy"], *end_center).with("r", decimals(f64::from(*end_radius), 6))
        }
    };
    let node = node.with("gradientUnits", "userSpaceOnUse");
    let stops = gradient.stops.iter().map(|stop| {
        let [r, g, b, a] = stop.color.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
        let node = Node::new("stop").with("offset", decimals(f64::from(stop.offset), 5));
        let node = node.with("stop-color", color([r, g, b, a]));
        if a < 255 { node.with("stop-opacity", decimals(f64::from(stop.color[3]), 4)) } else { node }
    });
    Node { children: stops.collect(), ..node.with("gradientTransform", matrix_data(matrix * gradient.transform)) }
}

fn color([r, g, b, _]: [u8; 4]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn blend_name(blend: BlendMode) -> Option<&'static str> {
    Some(match blend {
        BlendMode::Normal => return None,
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::HardLight => "hard-light",
        BlendMode::SoftLight => "soft-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
    })
}

/// Sets how lines look. Their width gets `scale` times larger.
fn set_stroke(node: &mut Node, stroke: &StrokeProps, scale: f64) {
    let length = |value: f32| decimals(f64::from(value) * scale, 4);
    node.set("stroke-width", length(stroke.line_width));
    match stroke.line_cap {
        Cap::Butt => {}
        Cap::Square => node.set("stroke-linecap", "square"),
        Cap::Round => node.set("stroke-linecap", "round"),
    }
    match stroke.line_join {
        Join::Miter => node.set("stroke-miterlimit", decimals(f64::from(stroke.miter_limit), 4)),
        Join::Bevel => node.set("stroke-linejoin", "bevel"),
        Join::Round => node.set("stroke-linejoin", "round"),
    }
    if !stroke.dash_array.is_empty() {
        let dashes: Vec<String> = stroke.dash_array.iter().map(|dash| length(*dash)).collect();
        node.set("stroke-dasharray", dashes.join(" "));
        node.set("stroke-dashoffset", length(stroke.dash_offset));
    }
}

/// Keeps lines visible. Like in other programs that show PDFs, they are at least as wide as a pixel.
fn set_width(node: &mut Node, width: f64) {
    node.attributes.retain(|(name, _)| *name != "stroke-width");
    node.set("stroke-width", decimals(width, 4));
    if width < 1.0 {
        node.set("$stroke-width", format!("max({}px,var(--pte-pixel,.5px))", decimals(width, 4)));
    }
}

struct ThinLine {
    path: String,
    width: f64,
}

/// Many programs draw lines as areas. If the path is nothing but thin rectangles of the same kind, returns the lines in
/// the middle of them.
fn thin_line(path: &BezPath) -> Option<ThinLine> {
    if path.elements().len() > FEW {
        return None;
    }
    let rects = rects(path)?;
    let first = rects.first()?;
    let is_flat = first.height() < first.width();
    let thickness = |rect: &Rect| if is_flat { rect.height() } else { rect.width() };
    let width = thickness(first);
    let is_same = |rect: &Rect| {
        let length = if is_flat { rect.width() } else { rect.height() };
        (thickness(rect) - width).abs() < 0.02 && length > width * 2.0
    };
    if width >= 1.0 || !rects.iter().all(is_same) {
        return None;
    }
    let mut path = BezPath::new();
    for rect in rects {
        let center = rect.center();
        if is_flat {
            path.move_to((rect.x0, center.y));
            path.line_to((rect.x1, center.y));
        } else {
            path.move_to((center.x, rect.y0));
            path.line_to((center.x, rect.y1));
        }
    }
    Some(ThinLine { path: path_data(&path), width })
}

fn matrix_data(matrix: Affine) -> String {
    let [a, b, c, d, e, f] = matrix.as_coeffs();
    if [a, b, c, d] == [1.0, 0.0, 0.0, 1.0] {
        return format!("translate({} {})", decimals(e, 4), decimals(f, 4));
    }
    let mut out = b"matrix(".to_vec();
    crate::write::push_matrix(&mut out, matrix);
    out.pop();
    out.push(b')');
    String::from_utf8(out).unwrap_or_default()
}

/// A path with absolute positions. Each is written as two numbers with a space between them, so that it's easy to move
/// some of them.
fn path_data(path: &BezPath) -> String {
    let elements = path.elements();
    let places = if elements.len() > FEW { 2 } else { 3 };
    let mut out = String::new();
    for element in elements {
        let (letter, points): (char, &[Point]) = match element {
            PathEl::MoveTo(a) => ('M', &[*a]),
            PathEl::LineTo(a) => ('L', &[*a]),
            PathEl::QuadTo(a, b) => ('Q', &[*a, *b]),
            PathEl::CurveTo(a, b, c) => ('C', &[*a, *b, *c]),
            PathEl::ClosePath => ('Z', &[]),
        };
        out.push(letter);
        for (i, point) in points.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(&decimals(point.x, places));
            out.push(' ');
            out.push_str(&decimals(point.y, places));
        }
    }
    out
}

fn tenths(value: f64) -> i64 {
    (value * 10.0).round() as i64
}

/// Writes a number of tenths, separated from a number before.
fn push_tenths(out: &mut String, value: i64) {
    if value >= 0 && out.ends_with(|last: char| last.is_ascii_digit()) {
        out.push(' ');
    }
    if value < 0 {
        out.push('-');
    }
    let (whole, rest) = (value.unsigned_abs() / 10, value.unsigned_abs() % 10);
    out.push_str(&whole.to_string());
    if rest > 0 {
        out.push('.');
        out.push_str(&rest.to_string());
    }
}

/// A path with positions relative to where it starts.
fn relative(path: &BezPath) -> String {
    let mut out = String::new();
    let (mut start, mut at) = ([0, 0], [0, 0]);
    let mut last = ' ';
    for element in path.elements() {
        let (letter, points): (char, &[Point]) = match element {
            PathEl::MoveTo(a) => ('m', &[*a]),
            PathEl::LineTo(a) => ('l', &[*a]),
            PathEl::QuadTo(a, b) => ('q', &[*a, *b]),
            PathEl::CurveTo(a, b, c) => ('c', &[*a, *b, *c]),
            PathEl::ClosePath => ('z', &[]),
        };
        if letter != last || letter == 'm' {
            out.push(letter);
            last = letter;
        }
        let from = at;
        for point in points {
            at = [tenths(point.x), tenths(point.y)];
            push_tenths(&mut out, at[0] - from[0]);
            push_tenths(&mut out, at[1] - from[1]);
        }
        match letter {
            'm' => start = at,
            'z' => at = start,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_paths() {
        let path = BezPath::from_svg("M10 20L30.5 20.25Q40 20 40 30C40 35 36 40 30 40Z").unwrap();
        assert_eq!(path_data(&path), "M10 20L30.5 20.25Q40 20 40 30C40 35 36 40 30 40Z");
        assert_eq!(relative(&path), "m10 20l20.5 0.3q9.5-0.3 9.5 9.7c0 5-4 10-10 10z");
    }

    #[test]
    fn finds_lines_drawn_as_areas() {
        let line = thin_line(&Rect::new(10.0, 20.0, 110.0, 20.5).to_path(0.1)).unwrap();
        assert_eq!((line.path.as_str(), line.width), ("M10 20.25L110 20.25", 0.5));
        assert!(thin_line(&Rect::new(10.0, 20.0, 110.0, 25.0).to_path(0.1)).is_none());
        assert!(thin_line(&Rect::new(10.0, 20.0, 10.5, 20.5).to_path(0.1)).is_none());
    }
}
