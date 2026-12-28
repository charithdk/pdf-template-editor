//! Writes down what is on the pages of a PDF.
//! Usage: analyse <file.pdf> [pages]

use pdf_template_reader::analysis::{Font, Place, analyse};
use pdf_template_reader::content::take_apart;
use pdf_template_reader::document::{Document, Paper};
use pdf_template_reader::library::Library;
use pdf_template_reader::links::links;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().expect("usage: analyse <file.pdf> [pages]");
    let pages: usize = arguments.next().map_or(usize::MAX, |pages| pages.parse().unwrap());
    let document = match Document::open(std::fs::read(&path).unwrap(), "") {
        Ok(document) => document,
        Err(error) => {
            println!("{}", serde_json::json!({ "error": error.message }));
            return;
        }
    };
    let mut results = Vec::new();
    let available = ["Carlito", "Liberation Sans", "Liberation Serif", "Liberation Mono", "Caladea"];
    let name = path.rsplit('/').next().unwrap();
    let mut library = Library::new(name, available.map(str::to_owned).to_vec());
    for (index, page) in document.pdf.pages().iter().enumerate().take(pages) {
        let paper = Paper::new(page);
        let start = std::time::Instant::now();
        let result = take_apart(&document, page, &paper).and_then(|content| {
            let links = links(&document, page, &paper);
            let mut name = |font: &Font| library.name(&document, &content.fonts[font.index].dict, font);
            let number = Place { number: index + 1, count: document.pdf.pages().len() };
            analyse(&document, &content, &paper, &links, number, &mut name)
        });
        let ms = start.elapsed().as_micros() as f64 / 1000.0;
        results.push(match result {
            Some(result) => serde_json::json!({ "page": result.page, "pieces": result.pieces.len(), "ms": ms }),
            None => serde_json::json!({ "page": null, "ms": ms }),
        });
    }
    println!("{}", serde_json::Value::Array(results));
    if let Ok(folder) = std::env::var("FONTS") {
        for (index, font) in library.own_fonts().enumerate() {
            std::fs::write(format!("{folder}/{name}-{index}.otf"), font.file).unwrap();
        }
    }
}
