// Copyright 2018 the Resvg Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

#[cfg(feature = "text")]
use crate::{Font, FontData, FontKey, FontResolver};
use crate::{ImageHrefResolver, ImageRendering, ShapeRendering, Size, TextRendering};

#[cfg(feature = "text")]
struct NoFonts;

#[cfg(feature = "text")]
impl FontResolver for NoFonts {
    fn select_font(&self, _: &Font) -> Option<FontKey> {
        None
    }

    fn select_fallback(&self, _: char, _: &Font, _: &[FontKey]) -> Option<FontKey> {
        None
    }

    fn load(&self, _: FontKey) -> Option<FontData> {
        None
    }
}

/// The default nesting limit when parsing.
pub const DEFAULT_MAX_DEPTH: u32 = 1024;

/// How much work an SVG may cause. Clones share what is left.
///
/// A small file can ask for an enormous amount of work, for example with masks inside each other
/// that are used twice on each level. So everything that a file can repeat is counted, in units of
/// very roughly 10 nanoseconds, and the parser gives up when nothing is left.
///
/// Parts that several elements share, such as clip paths, are only converted once. But each use
/// costs as much as the conversion did. That way, everything that goes through the finished tree
/// can visit them once for each use without taking much longer than the parser did.
#[derive(Clone, Debug)]
pub struct Work(Arc<AtomicI64>);

impl Work {
    /// Allows this much work.
    pub fn new(limit: u64) -> Self {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        Self(Arc::new(AtomicI64::new(limit)))
    }

    /// Counts the work for some things, and tells whether there was enough left for them.
    pub fn spend(&self, count: usize, price: usize) -> bool {
        let [count, price] = [count, price].map(|n| i64::try_from(n).unwrap_or(i64::MAX));
        self.take(count.saturating_mul(price))
    }

    /// Whether more was asked for than there was.
    pub fn is_used_up(&self) -> bool {
        self.left() < 0
    }

    /// What is left, which is less than nothing if more was asked for.
    pub fn left(&self) -> i64 {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn take(&self, amount: i64) -> bool {
        let left = self.left().saturating_sub(amount);
        self.0.store(left, Ordering::Relaxed);
        left >= 0
    }
}

impl Default for Work {
    fn default() -> Self {
        Self::new(u64::MAX)
    }
}

/// Processing options.
#[derive(Clone, Debug)]
pub struct Options {
    /// Directory that will be used during relative paths resolving.
    ///
    /// Expected to be the same as the directory that contains the SVG file,
    /// but can be set to any.
    ///
    /// Default: `None`
    pub resources_dir: Option<std::path::PathBuf>,

    /// Target DPI.
    ///
    /// Impacts units conversion.
    ///
    /// Default: 96.0
    pub dpi: f32,

    /// A default font family.
    ///
    /// Will be used when no `font-family` attribute is set in the SVG.
    ///
    /// Default: Times New Roman
    pub font_family: String,

    /// A default font size.
    ///
    /// Will be used when no `font-size` attribute is set in the SVG.
    ///
    /// Default: 12
    pub font_size: f32,

    /// A list of languages.
    ///
    /// Will be used to resolve a `systemLanguage` conditional attribute.
    ///
    /// Format: en, en-US.
    ///
    /// Default: `[en]`
    pub languages: Vec<String>,

    /// Specifies the default shape rendering method.
    ///
    /// Will be used when an SVG element's `shape-rendering` property is set to `auto`.
    ///
    /// Default: GeometricPrecision
    pub shape_rendering: ShapeRendering,

    /// Specifies the default text rendering method.
    ///
    /// Will be used when an SVG element's `text-rendering` property is set to `auto`.
    ///
    /// Default: OptimizeLegibility
    pub text_rendering: TextRendering,

    /// Specifies the default image rendering method.
    ///
    /// Will be used when an SVG element's `image-rendering` property is set to `auto`.
    ///
    /// Default: OptimizeQuality
    pub image_rendering: ImageRendering,

    /// Default viewport size to assume if there is no `viewBox` attribute and
    /// the `width` or `height` attributes are relative.
    ///
    /// Default: `(100, 100)`
    pub default_size: Size,

    /// A CSS stylesheet that should be injected into the SVG. Can be used to overwrite
    /// certain attributes.
    pub style_sheet: Option<String>,

    /// The maximum nesting allowed while parsing. If this limit is exceeded,
    /// the parser will return an error.
    pub max_depth: u32,

    /// The work that is left. If more is needed, the parser will return an error.
    ///
    /// Default: practically without a limit
    pub work: Work,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            resources_dir: None,
            dpi: 96.0,
            // Default font is user-agent dependent so we can use whichever we like.
            font_family: "Times New Roman".to_owned(),
            font_size: 12.0,
            languages: vec!["en".to_string()],
            shape_rendering: ShapeRendering::default(),
            text_rendering: TextRendering::default(),
            image_rendering: ImageRendering::default(),
            default_size: Size::from_wh(100.0, 100.0).unwrap(),
            style_sheet: None,
            max_depth: DEFAULT_MAX_DEPTH,
            work: Work::default(),
        }
    }
}

impl Options {
    /// Converts a relative path into absolute relative to the SVG file itself.
    ///
    /// If `Options::resources_dir` is not set, returns itself.
    pub fn get_abs_path(&self, rel_path: &std::path::Path) -> std::path::PathBuf {
        match self.resources_dir {
            Some(ref dir) => dir.join(rel_path),
            None => rel_path.into(),
        }
    }
}

/// Resolves the external resources a document refers to while it is parsed.
#[derive(Debug)]
pub struct Resolvers<'a> {
    /// Specifies the way `xlink:href` in `<image>` elements should be handled.
    ///
    /// Default: see type's documentation for details
    pub image_href: ImageHrefResolver<'a>,

    /// Selects and loads the fonts used by text.
    ///
    /// Default: a resolver without any fonts.
    #[cfg(feature = "text")]
    pub font: &'a dyn FontResolver,
}

impl Default for Resolvers<'_> {
    fn default() -> Self {
        Resolvers {
            image_href: ImageHrefResolver::default(),
            #[cfg(feature = "text")]
            font: &NoFonts,
        }
    }
}
