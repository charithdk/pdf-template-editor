//! Lists the words of a page, to find out why something is read the way it is.
use pdf_template_reader::content::{Kind, take_apart};
use pdf_template_reader::document::{Document, Paper};

fn main() {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().unwrap();
    let page: usize = arguments.next().unwrap().parse().unwrap();
    let document = Document::open(std::fs::read(path).unwrap(), "").unwrap();
    let page = &document.pdf.pages()[page - 1];
    let paper = Paper::new(page);
    let content = take_apart(&document, page, &paper).unwrap();
    for (index, atom) in content.atoms.iter().enumerate() {
        let b = atom.bounds;
        let place = format!("{:.1} {:.1} {:.1} {:.1}", b.x0, paper.size[1] - b.y1, b.x1, paper.size[1] - b.y0);
        match &atom.kind {
            Kind::Word(word) => {
                let letters = &content.letters[word.letters.clone()];
                let first = &letters[0];
                let end = &letters[letters.len() - 1];
                println!(
                    "{index} word {:?} x {:.2}-{:.2} y {:.2} size {:.2} font {} upright {} hidden {} [{place}]",
                    content.text(atom),
                    first.x,
                    end.x + end.advance,
                    paper.size[1] - first.y,
                    word.size,
                    word.font,
                    word.is_upright,
                    atom.hidden
                );
            }
            Kind::Path(path) => println!(
                "{index} path fill {} stroke {:?} elements {} hidden {} [{place}]",
                path.fill.is_some(),
                path.stroke,
                path.path.elements().len(),
                atom.hidden
            ),
            Kind::Picture(_) => println!("{index} picture hidden {} [{place}]", atom.hidden),
        }
    }
}
