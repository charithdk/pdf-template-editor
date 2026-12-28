//! Makes a PDF on the command line, for working on the engine:
//!
//!     cargo run --example render -- template.json data.json out.pdf '{"standards":["PDF/A-4"]}'
//!
//! Without a data file (`-`) it uses the template's own sample data. It knows the fonts of the npm package, and the fonts
//! and images of the tests in `parity`.

use pdf_template_engine::engine::Engine;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::{fs, io};

fn files(folder: &str) -> io::Result<Vec<PathBuf>> {
    let folder = fs::read_dir(format!("{}/../{folder}", env!("CARGO_MANIFEST_DIR")))?;
    let mut files = folder.map(|file| file.map(|file| file.path())).collect::<io::Result<Vec<_>>>()?;
    files.sort();
    Ok(files)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [template, data, output, options @ ..] = args.as_slice() else {
        return Err("Usage: render <template.json> <data.json or -> <out.pdf> [options as JSON]".into());
    };
    let mut engine = Engine::default();
    for file in [files("packages/pdf-template-editor/fonts")?, files("parity/fonts")?].concat() {
        if file.extension().is_some_and(|ending| ending == "ttf" || ending == "otf") {
            engine.add_font(fs::read(file)?)?;
        }
    }
    for file in files("parity/images")? {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        engine.add_image(Some(format!("images/{name}")), fs::read(&file)?)?;
    }
    engine.open_document(fs::read_to_string(template)?)?;
    let data = if data == "-" {
        let info: Value = serde_json::from_str(&engine.info()?)?;
        info["sample"].to_string()
    } else {
        fs::read_to_string(data)?
    };
    let mut all: Value = serde_json::from_str(options.first().map_or("{}", String::as_str))?;
    if all.get("date").is_none() {
        all["date"] = json!("2026-12-22T10:00:00Z");
    }
    let started = std::time::Instant::now();
    let pdf = engine.render(&data, &all.to_string())?;
    println!("{} bytes in {:.1} ms", pdf.len(), started.elapsed().as_secs_f64() * 1000.0);
    fs::write(output, pdf)?;
    Ok(())
}
