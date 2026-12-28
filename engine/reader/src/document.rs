//! A PDF that someone has opened.

use crate::error::{Code, Error, Result};
use crate::opentype;
use hayro_font::hayro_cmap::CidFamily;
use hayro_font::{FontCache, FontData, FontQuery};
use hayro_interpret::InterpreterSettings;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Number, ObjectIdentifier, Rect, Stream};
use hayro_interpret::hayro_syntax::page::{A4, Page, Rotation};
use hayro_interpret::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro_interpret::kurbo::Affine;
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

/// Chinese, Japanese and Korean text often has fonts that aren't in the file. The standard fonts don't have its letters,
/// so it gets this one, which has none at all. On the screen, the browser draws them with a font of the computer.
static BLANK: LazyLock<FontData> = LazyLock::new(|| Arc::new(opentype::Font::blank().write()));

pub fn is_blank(font: &FontData) -> bool {
    std::ptr::addr_eq(Arc::as_ptr(font), Arc::as_ptr(&BLANK))
}

fn settings() -> InterpreterSettings {
    use CidFamily::{AdobeCNS1, AdobeGB1, AdobeJapan1, AdobeKorea1};
    let usual = InterpreterSettings::default();
    let resolve = usual.font_resolver.clone();
    let resolver = move |query: &FontQuery| {
        let FontQuery::Fallback(font) = query else { return resolve(query) };
        let letters = font.character_collection.as_ref().map(|collection| &collection.family);
        match letters {
            Some(AdobeCNS1 | AdobeGB1 | AdobeJapan1 | AdobeKorea1) => Some((BLANK.clone(), 0)),
            _ => resolve(query),
        }
    };
    InterpreterSettings { font_resolver: Arc::new(resolver), ..usual }
}

/// The longest page that a PDF should have, in points. Some have larger ones, whose points are larger too.
const MAX_LENGTH: f64 = 14_400.0;
/// Pages are in groups of groups. In damaged files, that can go round in circles.
const MOST_GROUPS: usize = 64;

/// Everything borrows from the file, so it stays in memory until the program ends. That's fine, because every file that
/// someone opens gets a program of its own.
pub struct Document {
    pub pdf: &'static Pdf,
    pub fonts: FontCache<'static>,
    pub settings: InterpreterSettings,
    layers: Layers,
    forms: RefCell<HashMap<ObjectIdentifier, &'static [u8]>>,
    page_numbers: OnceCell<HashMap<ObjectIdentifier, usize>>,
}

impl Document {
    pub fn open(file: Vec<u8>, password: &str) -> Result<Self> {
        let pdf = Pdf::new_with_password(file, password).map_err(|error| match error {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) if password.is_empty() => {
                Error::new(Code::PasswordNeeded, "This PDF is locked. To open it, enter its password.")
            }
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => {
                Error::new(Code::PasswordNeeded, "That isn't the password of this PDF.")
            }
            LoadPdfError::Decryption(_) => {
                Error::new(Code::InvalidPdf, "This PDF is locked in a way that can't be opened here.")
            }
            LoadPdfError::Invalid => Error::new(Code::InvalidPdf, "This file isn't a PDF, or it's damaged."),
        })?;
        let pdf: &'static Pdf = Box::leak(Box::new(pdf));
        if pdf.pages().is_empty() {
            return Err(Error::new(Code::InvalidPdf, "This PDF has no pages, or it's damaged."));
        }
        if pdf.pages().iter().any(|page| Paper::new(page).size.iter().any(|length| *length > MAX_LENGTH)) {
            let message = "This PDF has pages that are longer than 5 metres. Pages of this size can't be edited here.";
            return Err(Error::new(Code::InvalidPdf, message));
        }
        let catalog = pdf.xref().get::<Dict>(pdf.xref().root_id()).unwrap_or_default();
        Ok(Document {
            pdf,
            fonts: FontCache::new(),
            settings: settings(),
            layers: Layers::new(&catalog),
            forms: RefCell::default(),
            page_numbers: OnceCell::new(),
        })
    }

    pub fn catalog(&self) -> Dict<'static> {
        self.pdf.xref().get(self.pdf.xref().root_id()).unwrap_or_default()
    }

    pub fn page(&self, index: usize) -> Option<&'static Page<'static>> {
        self.pdf.pages().get(index)
    }

    /// Where every page is in the document, by the object that it is.
    pub fn page_numbers(&self) -> &HashMap<ObjectIdentifier, usize> {
        self.page_numbers.get_or_init(|| {
            let pages = self.pdf.pages().iter().enumerate();
            pages.filter_map(|(i, page)| Some((page.raw().obj_id()?, i))).collect()
        })
    }

    /// The font of a dictionary, or nothing if it's damaged.
    pub fn font(&self, dict: &Dict<'static>) -> Option<hayro_font::Font<'static>> {
        self.fonts.font(dict, &self.settings.font_resolver, &self.settings.cmap_resolver)
    }

    /// The instructions of a form.
    pub fn form(&self, form: &Stream<'static>) -> Option<&'static [u8]> {
        let id = form.obj_id();
        if let Some(content) = self.forms.borrow().get(&id).filter(|_| id.obj_number > 0) {
            return Some(content);
        }
        let content: &'static [u8] = Vec::leak(form.decoded_data().ok()?.into_owned());
        self.forms.borrow_mut().insert(id, content);
        Some(content)
    }

    /// Whether a layer is on when someone opens the file.
    pub fn is_on(&self, layer: &Dict<'static>, id: Option<ObjectIdentifier>) -> bool {
        self.layers.is_on(layer, id)
    }
}

/// The size of pages that don't say theirs, like in other programs.
const LETTER: Rect = Rect::new(0.0, 0.0, 612.0, 792.0);

/// The size of a page and the part of it that is shown.
fn boxes(page: &Page) -> [Rect; 2] {
    let edges = |rect: Rect| [rect.x0, rect.y0, rect.x1, rect.y1];
    let boxes = [page.media_box(), page.crop_box()];
    if edges(boxes[0]) != edges(A4) || has_size(page) {
        return boxes;
    }
    // That's what pages get that don't say their size. The part that is shown is the same if they don't say that either.
    boxes.map(|one| if edges(one) == edges(A4) { LETTER } else { one })
}

/// Whether a page or one of the groups that it's in says how large it is.
fn has_size(page: &Page) -> bool {
    let mut node = Some(page.raw().clone());
    for _ in 0..MOST_GROUPS {
        let Some(dict) = node else { return false };
        if dict.get::<Rect>(b"MediaBox").is_some() {
            return true;
        }
        node = dict.get::<Dict>(b"Parent");
    }
    false
}

/// How a page is turned and cut, which the parts of a page don't have to know about.
pub struct Paper {
    /// In points, the way the page is shown. Rounded, because templates contain it.
    pub size: [f64; 2],
    /// From the space of the page to one that starts at the bottom left corner of what is shown.
    pub matrix: Affine,
}

impl Paper {
    pub fn new(page: &Page) -> Self {
        let [paper, part] = boxes(page);
        let shown = [part.intersect(paper), paper, LETTER];
        let shown = shown.into_iter().find(|rect| rect.width() >= 1.0 && rect.height() >= 1.0).unwrap_or(LETTER);
        let (width, height) = (shown.width(), shown.height());
        let unit = page.raw().get::<Number>(b"UserUnit").map_or(1.0, |unit| unit.as_f64());
        let unit = if (0.01..=100.0).contains(&unit) { unit } else { 1.0 };
        let turned = match page.rotation() {
            Rotation::None => Affine::IDENTITY,
            Rotation::Horizontal => Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, width]),
            Rotation::Flipped => Affine::new([-1.0, 0.0, 0.0, -1.0, width, height]),
            Rotation::FlippedHorizontal => Affine::new([0.0, 1.0, -1.0, 0.0, height, 0.0]),
        };
        let size = match page.rotation() {
            Rotation::None | Rotation::Flipped => [width, height],
            _ => [height, width],
        };
        Paper {
            size: size.map(|length| (length * unit * 100.0).round() / 100.0),
            matrix: Affine::scale(unit) * turned * Affine::translate((-shown.x0, -shown.y0)),
        }
    }
}

/// The layers that are off when someone opens the file.
struct Layers {
    off: HashSet<ObjectIdentifier>,
}

impl Layers {
    fn new(catalog: &Dict<'static>) -> Self {
        let mut off = HashSet::new();
        if let Some(properties) = catalog.get::<Dict>(b"OCProperties")
            && let Some(config) = properties.get::<Dict>(b"D")
        {
            let ids = |dict: &Dict<'static>, key: &[u8]| -> Vec<ObjectIdentifier> {
                let entries = dict.get::<Array>(key).unwrap_or_default();
                entries.raw_iter().filter_map(|entry| entry.as_obj_ref().map(Into::into)).collect()
            };
            if config.get::<Name>(b"BaseState").as_deref() == Some(b"OFF") {
                off.extend(ids(&properties, b"OCGs"));
            }
            for id in ids(&config, b"ON") {
                off.remove(&id);
            }
            off.extend(ids(&config, b"OFF"));
        }
        Layers { off }
    }

    fn is_on(&self, layer: &Dict<'static>, id: Option<ObjectIdentifier>) -> bool {
        if layer.get::<Name>(b"Type").as_deref() != Some(b"OCMD") {
            return id.is_none_or(|id| !self.off.contains(&id));
        }
        // A combination of layers.
        let layers: Vec<ObjectIdentifier> = match layer.get_ref(b"OCGs") {
            Some(id) if layer.get::<Array>(b"OCGs").is_none() => vec![id.into()],
            _ => {
                let layers = layer.get::<Array>(b"OCGs").unwrap_or_default();
                layers.raw_iter().filter_map(|entry| entry.as_obj_ref().map(Into::into)).collect()
            }
        };
        let mut states = layers.iter().map(|id| !self.off.contains(id));
        layers.is_empty()
            || match layer.get::<Name>(b"P").as_deref() {
                Some(b"AllOn") => states.all(|on| on),
                Some(b"AnyOff") => states.any(|on| !on),
                Some(b"AllOff") => states.all(|on| !on),
                _ => states.any(|on| on),
            }
    }
}
