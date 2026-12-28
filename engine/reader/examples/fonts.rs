//! Makes fonts out of the letters of a PDF.
//! Usage: fonts <file.pdf> <folder> [pages]

use pdf_template_reader::analysis::{Place, analyse};
use pdf_template_reader::content::take_apart;
use pdf_template_reader::document::{Document, Paper};
use pdf_template_reader::library::Library;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().expect("usage: fonts <file.pdf> <folder> [pages]");
    let folder = arguments.next().expect("usage: fonts <file.pdf> <folder> [pages]");
    let pages: usize = arguments.next().map_or(3, |pages| pages.parse().unwrap());
    let Ok(document) = Document::open(std::fs::read(&path).unwrap(), "") else { return };
    let name = path.rsplit('/').next().unwrap();
    let available = ["Carlito", "Liberation Sans", "Liberation Serif", "Liberation Mono", "Caladea"];
    let mut library = Library::new(name, available.map(str::to_owned).to_vec());
    let start = std::time::Instant::now();
    for page in document.pdf.pages().iter().take(pages) {
        let paper = Paper::new(page);
        if let Some(content) = take_apart(&document, page, &paper) {
            analyse(&document, &content, &paper, &[], Place { number: 1, count: 1 }, &mut |font| {
                library.name(&document, &content.fonts[font.index].dict, font)
            });
        }
    }
    let ms = start.elapsed().as_millis();
    for (index, font) in library.own_fonts().enumerate() {
        let file = format!("{folder}/{name}-{index}.otf");
        println!(
            "{name}\t{}\t{}\t{}\t{}\t{}\t{ms}",
            font.family,
            if font.is_bold { "bold" } else { "" },
            if font.is_italic { "italic" } else { "" },
            font.similar,
            font.file.len()
        );
        std::fs::write(file, font.file).unwrap();
    }
}
