//! Draws the first pages of a PDF as SVG files, taken apart and put together again like in the editor.
//! Usage: draw <file.pdf> <start of the names> [pages]

use pdf_template_reader::clean::{self, Form};
use pdf_template_reader::content::take_apart;
use pdf_template_reader::document::{Document, Paper};
use pdf_template_reader::draw::{Drawing, Node, draw};
use pdf_template_reader::hayro_syntax::Pdf;

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, rest @ ..] = &paths[..] else { panic!("usage: draw <file.pdf> <start of the names> [pages]") };
    let pages = rest.first().map_or(3, |pages| pages.parse().unwrap());
    let document = match Document::open(std::fs::read(from).unwrap(), "") {
        Ok(document) => document,
        Err(error) => {
            println!("{{\"error\":\"{error}\"}}");
            return;
        }
    };
    for (i, page) in document.pdf.pages().iter().enumerate().take(pages) {
        let paper = Paper::new(page);
        let start = std::time::Instant::now();
        let content = take_apart(&document, page, &paper);
        let apart = start.elapsed().as_micros();
        let start = std::time::Instant::now();
        let mut size = 0;
        let drawing = match &content {
            Some(content) => {
                // Pieces of ten atoms, to see that they work on their own.
                let atoms: Vec<usize> = (0..content.atoms.len()).filter(|i| !content.atoms[*i].hidden).collect();
                let pieces: Vec<Vec<u8>> = atoms.chunks(10).map(|atoms| content.join(atoms)).collect();
                let form = |page| if page == i { Form::Pieces(content, &pieces) } else { Form::Empty };
                let file = clean::write(&document, false, form);
                size = file.len();
                draw(&Pdf::new(file).unwrap(), i, &document.settings)
            }
            None => draw(document.pdf, i, &document.settings),
        };
        let drawn = start.elapsed().as_micros();
        let json = serde_json::to_string(&(&drawing.pieces, &drawing.definitions)).unwrap().len();
        let pictures: usize = drawing.pictures.iter().map(|picture| picture.data.len()).sum();
        std::fs::write(format!("{to}-{}.svg", i + 1), svg(&drawing, paper.size)).unwrap();
        println!(
            "{{\"page\":{},\"apart_us\":{apart},\"draw_us\":{drawn},\"file\":{size},\"json\":{json},\"pictures\":{pictures}}}",
            i + 1
        );
    }
}

fn svg(drawing: &Drawing, [width, height]: [f64; 2]) -> String {
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         viewBox=\"0 0 {width} {height}\" style=\"--pte-pixel:1px\">\n<defs>"
    );
    let pictures: Vec<String> = drawing
        .pictures
        .iter()
        .map(|picture| format!("data:{};base64,{}", picture.kind, base64(&picture.data)))
        .collect();
    drawing.definitions.iter().for_each(|node| push(node, &pictures, &mut out));
    out.push_str("</defs>\n");
    for piece in &drawing.pieces {
        out.push_str("<g>");
        piece.iter().for_each(|node| push(node, &pictures, &mut out));
        out.push_str("</g>\n");
    }
    out + "</svg>\n"
}

fn push(node: &Node, pictures: &[String], out: &mut String) {
    out.push_str(&format!("<{}", node.tag));
    let mut style = String::new();
    let mut text = "";
    for (name, value) in &node.attributes {
        if *name == "#" {
            text = value;
            continue;
        }
        if let Some(name) = name.strip_prefix('$') {
            style.push_str(&format!("{name}:{value};"));
        } else if let Some(number) = value.strip_prefix("@image") {
            out.push_str(&format!(" {name}=\"{}\"", pictures[number.parse::<usize>().unwrap()]));
        } else {
            out.push_str(&format!(" {name}=\"{}\"", value.replace('@', "")));
        }
    }
    if !style.is_empty() {
        out.push_str(&format!(" style=\"{style}\""));
    }
    out.push('>');
    out.push_str(text);
    node.children.iter().for_each(|child| push(child, pictures, out));
    out.push_str(&format!("</{}>", node.tag));
}

fn base64(data: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for chunk in data.chunks(3) {
        let bits = chunk.iter().fold(0u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * i)) as usize & 63];
            out.push(if i <= chunk.len() { letter as char } else { '=' });
        }
    }
    out
}
