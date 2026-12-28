//! Writes the pages of a PDF twice: as they are, and taken apart and put together again.
//! Usage: clean <file.pdf> <whole.pdf> <pieces.pdf>

use pdf_template_reader::clean::{self, Form};
use pdf_template_reader::content::take_apart;
use pdf_template_reader::document::{Document, Paper};

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let [from, whole, pieces] = &paths[..] else { panic!("usage: clean <file.pdf> <whole.pdf> <pieces.pdf>") };
    let start = std::time::Instant::now();
    let document = match Document::open(std::fs::read(from).unwrap(), "") {
        Ok(document) => document,
        Err(error) => {
            println!("{{\"error\":\"{error}\"}}");
            return;
        }
    };
    let opened = start.elapsed().as_millis();
    std::fs::write(whole, clean::write(&document, true, |_| Form::Whole)).unwrap();
    let start = std::time::Instant::now();
    let contents: Vec<_> = document
        .pdf
        .pages()
        .iter()
        .map(|page| {
            let content = take_apart(&document, page, &Paper::new(page))?;
            let all: Vec<usize> = (0..content.atoms.len()).collect();
            let pieces = [content.join(&all)];
            Some((content, pieces))
        })
        .collect();
    let apart = start.elapsed().as_millis();
    let file = clean::write(&document, true, |i| match &contents[i] {
        Some((content, pieces)) => Form::Pieces(content, pieces),
        None => Form::Empty,
    });
    std::fs::write(pieces, file).unwrap();
    let failed = contents.iter().filter(|content| content.is_none()).count();
    let atoms: usize = contents.iter().flatten().map(|(content, _)| content.atoms.len()).sum();
    println!(
        "{{\"pages\":{},\"failed\":{failed},\"atoms\":{atoms},\"open_ms\":{opened},\"apart_ms\":{apart}}}",
        contents.len()
    );
}
