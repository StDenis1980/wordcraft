//! A chart from a Word file takes a new title, legend and data labels in its own markup: what
//! the model leaves out (fills, the embedded workbook) stays, and Undo goes back.

use serde_json::json;
use wordcraft_doc::Pos;
use wordcraft_doc::para::InlineObject;

use crate::Session;

const CHART: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></c:spPr><c:invertIfNegative val="0"/><c:cat><c:strRef><c:f>Sheet1!$A$2:$A$3</c:f><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Jan</c:v></c:pt><c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>20</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:gapWidth val="150"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea><c:legend><c:legendPos val="r"/><c:overlay val="0"/></c:legend><c:plotVisOnly val="1"/></c:chart><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#;

/// A .docx with one inline chart (a part with a workbook), as Word writes them.
fn docx_with_chart() -> Vec<u8> {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    let rels = |items: &[(&str, &str, &str)]| {
        let list: String = items.iter().map(|(id, t, g)| format!(r#"<Relationship Id="{id}" Type="{R}/{t}" Target="{g}"/>"#)).collect();
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{PR}">{list}</Relationships>"#)
    };
    let document = format!(
        r#"<w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><w:body><w:p><w:r><w:t>Before </w:t></w:r><w:r><w:drawing><wp:inline><wp:extent cx="4572000" cy="2743200"/><wp:docPr id="1" name="Chart 1"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId5"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:body></w:document>"#
    );
    let files: Vec<(&str, Vec<u8>)> = vec![
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#.to_vec(),
        ),
        ("_rels/.rels", rels(&[("rId1", "officeDocument", "word/document.xml")]).into_bytes()),
        ("word/_rels/document.xml.rels", rels(&[("rId5", "chart", "charts/chart1.xml")]).into_bytes()),
        ("word/document.xml", document.into_bytes()),
        ("word/charts/chart1.xml", CHART.as_bytes().to_vec()),
        ("word/charts/_rels/chart1.xml.rels", rels(&[("rId1", "package", "../embeddings/Microsoft_Excel_Sheet1.xlsx")]).into_bytes()),
        ("word/embeddings/Microsoft_Excel_Sheet1.xlsx", b"PK-not-really-a-workbook".to_vec()),
    ];
    let mut zip = craft_zip::Writer::new();
    for (name, bytes) in files {
        zip.add(name, &bytes, craft_zip::Compression::Deflated).unwrap();
    }
    zip.finish().unwrap()
}

fn chart_items(s: &Session) -> usize {
    match s.doc.para_at(&Pos::body(0, 0)).and_then(|p| p.objects.first()) {
        Some(InlineObject::Graphic { graphic, .. }) => graphic.items.len(),
        _ => 0,
    }
}

fn select_chart(s: &mut Session) {
    let at = "Before ".len();
    let end = at + wordcraft_doc::para::OBJ.len_utf8();
    s.run("select.range", &json!({"anchor": Pos::body(0, at), "focus": Pos::body(0, end)})).unwrap();
}

#[test]
fn a_chart_from_word_changes_title_legend_and_labels_but_keeps_its_workbook() {
    let mut s = Session::new(crate::io::open_bytes("c.docx", &docx_with_chart()).unwrap());
    select_chart(&mut s);
    assert!(s.run("chart.editData", &json!({"data": {"categories": ["a"]}})).is_err(), "the data of a chart from Word is not edited yet");
    let plain = chart_items(&s);
    assert!(plain > 0, "the chart is drawn");
    let r = s.run("chart.title", &json!({"text": "Quarterly sales"})).unwrap();
    assert_eq!(r["chart"]["title"], "Quarterly sales");
    let titled = chart_items(&s);
    assert!(titled > plain, "the title is drawn: {plain} then {titled}");
    s.run("chart.legend", &json!({"pos": "none"})).unwrap();
    let r = s.run("chart.dataLabels", &json!({"on": true})).unwrap();
    assert_eq!(r["chart"]["dataLabels"], true);
    assert_eq!(r["chart"]["legend"], serde_json::Value::Null);
    // Saved, the chart is the one from the file: its fill, its workbook, and the changes.
    let bytes = crate::io::save_bytes("c.docx", &s.doc).unwrap();
    let mut zip = craft_zip::Archive::open(&bytes, craft_zip::Limits { max_entries: 1000, max_total_bytes: 16 << 20 }).unwrap();
    let names: Vec<String> = zip.names().map(|n| n.to_string()).collect();
    assert!(names.iter().any(|n| n.starts_with("word/embeddings/")), "the workbook is kept: {names:?}");
    let part = names.iter().find(|n| n.starts_with("word/charts/chart") && n.ends_with(".xml")).expect("a chart part");
    let xml = String::from_utf8(zip.read(part, 1 << 20).unwrap().unwrap()).unwrap();
    for kept in ["FF0000", "Sheet1!$B$2:$B$3", "externalData", "Quarterly sales"] {
        assert!(xml.contains(kept), "the saved chart keeps {kept}");
    }
    assert!(!xml.contains("<c:legend"), "the legend is gone");
    // Undo goes back to the chart as read.
    for _ in 0..3 {
        assert!(s.undo());
    }
    assert_eq!(chart_items(&s), plain);
}
