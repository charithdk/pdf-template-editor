//! Title, dates and the standards a file claims to follow, in the XML format (XMP) that PDF uses.

use crate::content::Details;
use crate::pdf::objects::{dict, text};
use crate::pdf::options::{Archive, Options};
use lopdf::Dictionary;

const PRODUCER: &str = "pdf-template-editor";

/// The same facts for older programs, which don't read the XML.
pub fn info(details: &Details, options: &Options) -> Dictionary {
    let date = text(&options.date.pdf());
    let mut info = dict([
        ("Producer", text(PRODUCER)),
        ("Creator", text(PRODUCER)),
        ("CreationDate", date.clone()),
        ("ModDate", date),
    ]);
    let Details { title, author, subject, keywords } = details;
    for (key, value) in [("Title", title), ("Author", author), ("Subject", subject), ("Keywords", keywords)] {
        if !value.is_empty() {
            info.set(key, text(value));
        }
    }
    info
}

pub fn xmp(details: &Details, options: &Options) -> String {
    let date = options.date.iso();
    let mut out = String::from(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
         <rdf:Description rdf:about=\"\" \
          xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
          xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" \
          xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" \
          xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\" \
          xmlns:pdfuaid=\"http://www.aiim.org/pdfua/ns/id/\">\n",
    );
    let Details { title, author, subject, keywords } = details;
    for (property, value) in [("title", title), ("description", subject)] {
        if !value.is_empty() {
            out.push_str(&format!(
                "<dc:{property}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:{property}>\n",
                escape(value)
            ));
        }
    }
    if !author.is_empty() {
        out.push_str(&format!("<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>\n", escape(author)));
    }
    if !keywords.is_empty() {
        out.push_str(&format!("<pdf:Keywords>{}</pdf:Keywords>\n", escape(keywords)));
    }
    out.push_str(&format!(
        "<pdf:Producer>{PRODUCER}</pdf:Producer>\n<xmp:CreatorTool>{PRODUCER}</xmp:CreatorTool>\n\
         <xmp:CreateDate>{date}</xmp:CreateDate>\n<xmp:ModifyDate>{date}</xmp:ModifyDate>\n"
    ));
    out.push_str(match options.archive {
        Some(Archive::A3a) => "<pdfaid:part>3</pdfaid:part>\n<pdfaid:conformance>A</pdfaid:conformance>\n",
        Some(Archive::A4) => "<pdfaid:part>4</pdfaid:part>\n<pdfaid:rev>2020</pdfaid:rev>\n",
        Some(Archive::A4f) => {
            "<pdfaid:part>4</pdfaid:part>\n<pdfaid:rev>2020</pdfaid:rev>\n<pdfaid:conformance>F</pdfaid:conformance>\n"
        }
        None => "",
    });
    out.push_str(match (options.accessible, options.pdf2) {
        (true, false) => "<pdfuaid:part>1</pdfuaid:part>\n",
        (true, true) => "<pdfuaid:part>2</pdfuaid:part>\n<pdfuaid:rev>2024</pdfuaid:rev>\n",
        (false, _) => "",
    });
    out.push_str("</rdf:Description>\n");
    if options.archive == Some(Archive::A3a) && options.accessible {
        out.push_str(UA_SCHEMA);
    }
    out.push_str("</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>");
    out
}

/// PDF/A-3 only accepts properties it knows. This describes the one that PDF/UA adds.
const UA_SCHEMA: &str = "<rdf:Description rdf:about=\"\" \
 xmlns:pdfaExtension=\"http://www.aiim.org/pdfa/ns/extension/\" \
 xmlns:pdfaSchema=\"http://www.aiim.org/pdfa/ns/schema#\" \
 xmlns:pdfaProperty=\"http://www.aiim.org/pdfa/ns/property#\">\n\
<pdfaExtension:schemas><rdf:Bag><rdf:li rdf:parseType=\"Resource\">\n\
<pdfaSchema:schema>PDF/UA identification schema</pdfaSchema:schema>\n\
<pdfaSchema:namespaceURI>http://www.aiim.org/pdfua/ns/id/</pdfaSchema:namespaceURI>\n\
<pdfaSchema:prefix>pdfuaid</pdfaSchema:prefix>\n\
<pdfaSchema:property><rdf:Seq><rdf:li rdf:parseType=\"Resource\">\n\
<pdfaProperty:name>part</pdfaProperty:name>\n\
<pdfaProperty:valueType>Integer</pdfaProperty:valueType>\n\
<pdfaProperty:category>internal</pdfaProperty:category>\n\
<pdfaProperty:description>PDF/UA version identifier</pdfaProperty:description>\n\
</rdf:li></rdf:Seq></pdfaSchema:property>\n\
</rdf:li></rdf:Bag></pdfaExtension:schemas>\n\
</rdf:Description>\n";

/// The details of a document have no characters that XML can't have.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
