//! A Strict (ISO/IEC 29500) file saved by Tinta Texto: the settings it keeps (with the footnote
//! and endnote separator listings) go with the Transitional main document, and its Strict
//! document properties parts are read (custom properties survive) instead of being carried as
//! `word/embeddings/part.xml`. The reader and writer are craft-docx; this checks them through
//! wordcraft-docx.
use std::io::{Read, Write};

const W_STRICT: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
const R_STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";

fn package() -> Vec<u8> {
    let ns = format!(r#"xmlns:w="{W_STRICT}" xmlns:r="{R_STRICT}""#);
    let rel = |id: &str, kind: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="{R_STRICT}/{kind}" Target="{target}"/>"#);
    let rels =
        |items: String| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{items}</Relationships>"#);
    let parts = [
        ("_rels/.rels", rels(rel("a", "officeDocument", "word/document.xml") + &rel("b", "customProperties", "docProps/custom.xml"))),
        ("word/_rels/document.xml.rels", rels(rel("a", "settings", "settings.xml"))),
        ("word/document.xml", format!(r#"<w:document {ns}><w:body><w:p><w:r><w:t>x</w:t></w:r></w:p></w:body></w:document>"#)),
        (
            "word/settings.xml",
            format!(r#"<w:settings {ns}><w:footnotePr><w:footnote w:id="-1"/><w:footnote w:id="0"/></w:footnotePr><w:doNotAutoCompressPictures/></w:settings>"#),
        ),
        (
            "docProps/custom.xml",
            r#"<Properties xmlns="http://purl.oclc.org/ooxml/officeDocument/customProperties" xmlns:vt="http://purl.oclc.org/ooxml/officeDocument/docPropsVTypes"><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" name="Project"><vt:lpwstr>Atlas</vt:lpwstr></property></Properties>"#.to_string(),
        ),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn part(saved: &[u8], name: &str) -> Option<String> {
    let mut xml = String::new();
    zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap().by_name(name).ok()?.read_to_string(&mut xml).unwrap();
    Some(xml)
}

#[test]
fn a_strict_files_kept_settings_are_saved_transitional_with_its_custom_properties() {
    let saved = wordcraft_docx::write(&wordcraft_docx::read(&package()).unwrap()).unwrap();
    let settings = part(&saved, "word/settings.xml").unwrap();
    assert!(!settings.contains("purl.oclc.org") && settings.contains("doNotAutoCompressPictures"), "{settings}");
    assert!(part(&saved, "word/embeddings/part.xml").is_none());
    let custom = part(&saved, "docProps/custom.xml").expect("custom properties kept");
    assert!(custom.contains("Project") && custom.contains("Atlas"), "{custom}");
}
