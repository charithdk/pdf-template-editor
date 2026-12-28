//! Finds out what the colours of a page look like on a screen. Files can mix them in many ways, such as from inks.

use crate::content::Content;
use crate::document::Document;
use crate::resources::Kind;
use crate::write::{Copier, Output, push, stream};
use hayro_interpret::font::GlyphRun;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::kurbo::{Affine, BezPath, Rect, Shape};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, Paint,
    SoftMask, interpret_page,
};
use std::collections::BTreeMap;

/// The colour of each atom that has one. Patterns and gradients have none.
pub struct Colors(Vec<Option<[u8; 3]>>);

impl Colors {
    pub fn new(document: &Document, content: &Content) -> Self {
        let mut wanted: BTreeMap<usize, bool> = BTreeMap::new();
        wanted.extend(content.atoms.iter().filter_map(|atom| content.color_of(atom)));
        let found = look(document, content, &wanted).unwrap_or_default();
        let colors = content.atoms.iter().map(|atom| {
            let color = *found.get(&content.color_of(atom)?.0)?;
            // The page below is white, almost always.
            Some(color.map(|part| (255.0 - (255.0 - f64::from(part)) * atom.opacity).round() as u8))
        });
        Colors(colors.collect())
    }

    pub fn of(&self, atom: usize) -> Option<[u8; 3]> {
        self.0[atom]
    }
}

/// Paints something in every colour on a page of its own, and looks at the result.
fn look(document: &Document, content: &Content, wanted: &BTreeMap<usize, bool>) -> Option<BTreeMap<usize, [u8; 3]>> {
    let mut output = Output::default();
    let mut copier = Copier::new(document.pdf.xref());
    let (catalog, tree, page) = (output.reserve(), output.reserve(), output.reserve());
    let mut data = Vec::new();
    for (place, (number, is_stroke)) in wanted.iter().enumerate() {
        data.extend_from_slice(b"q ");
        data.extend_from_slice(content.instructions(*number));
        let shape = if *is_stroke { "0 m" } else { "0 1 1 re f" };
        push(&mut data, format_args!(" {place} {shape} "));
        if *is_stroke {
            push(&mut data, format_args!("{} 0 l S ", place + 1));
        }
        data.extend_from_slice(b"Q\n");
    }
    let data = output.add(stream(b"", &data));
    let resources = content.registry.write_some(|kind| kind == Kind::ColorSpace, &mut output, &mut copier);
    output.set(catalog, format!("<</Type/Catalog/Pages {tree} 0 R>>").into_bytes());
    output.set(tree, format!("<</Type/Pages/Count 1/Kids[{page} 0 R]>>").into_bytes());
    let size = wanted.len() + 1;
    let dict = format!("<</Type/Page/Parent {tree} 0 R/MediaBox[0 0 {size} 1]/Contents {data} 0 R/Resources");
    output.set(page, [dict.as_bytes(), &resources, b">>"].concat());
    copier.finish(&mut output);

    let pdf = Pdf::new(output.finish(catalog)).ok()?;
    let page = pdf.pages().first()?;
    let cache = InterpreterCache::new();
    let area = Rect::new(0.0, 0.0, size as f64, 1.0);
    let mut context = Context::new(Affine::IDENTITY, area, &cache, pdf.xref(), document.settings.clone());
    let mut eye = Eye(BTreeMap::new());
    interpret_page(page, &mut context, &mut eye);
    let at = wanted.keys().enumerate();
    Some(at.filter_map(|(place, number)| Some((*number, *eye.0.get(&place)?))).collect())
}

/// Sees the colour at each place.
struct Eye(BTreeMap<usize, [u8; 3]>);

impl Device<'_> for Eye {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'_>, _: &DrawMode) {
        if let Paint::Color(color) = &props.paint {
            let place = (props.transform * path).bounding_box().x0.round().max(0.0) as usize;
            let [r, g, b, _] = color.to_rgba().to_rgba8();
            self.0.insert(place, [r, g, b]);
        }
    }

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode, _: bool, _: bool) {}

    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, '_>, _: DrawProps<'_>, _: &DrawMode) {}

    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}
}
