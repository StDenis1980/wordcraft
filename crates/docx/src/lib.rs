//! WordCraft DOCX reader and writer (ECMA-376 / ISO/IEC 29500 WordprocessingML).
//!
//! Delegates file-format parsing and serialization to `craft-docx`, adapting
//! between the shared `craft-wordmodel` and WordCraft's application document model.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod fit;
mod model_bridge;

pub use craft_docx::{
    DEFAULT_SPIN_COUNT, DocxError, EmbeddedFont, Flavor, MAX_PASSWORD_CHARS, MAX_SOURCES, MAX_XML_FILE, PASSWORD_REQUIRED, PasswordCheck,
    WRONG_PASSWORD, XmlKind, check_password, check_protection_password, encrypt, encrypt_standard_for_tests, encrypt_with_spin_count, package_title,
    protection_hash, sniff_xml,
};

pub fn decrypt(bytes: &[u8], password: Option<&str>) -> Result<Vec<u8>, DocxError> {
    wordcraft_doc::cfb_guard::check(bytes).map_err(DocxError::Xml)?;
    craft_docx::decrypt(bytes, password)
}

pub fn is_encrypted(bytes: &[u8]) -> bool {
    wordcraft_doc::cfb_guard::check(bytes).is_ok() && craft_docx::is_encrypted(bytes)
}

pub use model_bridge::{from_shared_model, to_shared_model};

/// Tinta Office: `docProps/app.xml` names the brand (Tinta Texto) as the application.
fn tinta_application_name() {
    craft_docx::set_application_name(wordcraft_brand::NAME);
}

/// An alternative format chunk's content, as a [`ChunkImporter`] gets it.
pub struct AltChunk<'a> {
    pub content_type: &'a str,
    pub part: &'a str,
    pub bytes: &'a [u8],
}

/// Turns a chunk into a document; `None` leaves the chunk out.
pub type ChunkImporter<'a> = &'a dyn Fn(&AltChunk) -> Option<wordcraft_doc::Document>;

/// How [`read_with`] reads a package.
#[derive(Clone, Copy, Default)]
pub struct ReadOptions<'a> {
    pub password: Option<&'a str>,
    pub chunks: Option<ChunkImporter<'a>>,
}

/// Read a package into WordCraft's document model.
pub fn read(bytes: &[u8]) -> Result<wordcraft_doc::Document, DocxError> {
    read_with(bytes, &Default::default())
}

/// Read a package with a password.
pub fn read_with_password(bytes: &[u8], password: Option<&str>) -> Result<wordcraft_doc::Document, DocxError> {
    read_with(bytes, &ReadOptions { password, ..Default::default() })
}

/// Read a package with options.
pub fn read_with(bytes: &[u8], opts: &ReadOptions) -> Result<wordcraft_doc::Document, DocxError> {
    let bridge_importer = |shared_chunk: &craft_docx::AltChunk| -> Option<craft_wordmodel::Document> {
        let importer = opts.chunks?;
        let chunk = AltChunk { content_type: shared_chunk.content_type, part: shared_chunk.part, bytes: shared_chunk.bytes };
        let doc = importer(&chunk)?;
        match to_shared_model(&doc) {
            Ok(shared) => Some(shared),
            Err(e) => {
                log::warn!("docx: dropping alt chunk {}: {e}", chunk.part);
                None
            }
        }
    };

    let shared_opts =
        craft_docx::ReadOptions { password: opts.password, chunks: opts.chunks.as_ref().map(|_| &bridge_importer as craft_docx::ChunkImporter) };

    let shared = craft_docx::read_with(bytes, &shared_opts)?;
    from_shared_model(shared)
}

/// Read a Word XML file (`.xml`).
pub fn read_xml(bytes: &[u8]) -> Result<wordcraft_doc::Document, DocxError> {
    let shared = craft_docx::read_xml(bytes)?;
    from_shared_model(shared)
}

/// Write a document as `.docx`.
pub fn write(doc: &wordcraft_doc::Document) -> Result<Vec<u8>, DocxError> {
    let shared = to_shared_model(doc)?;
    tinta_application_name();
    craft_docx::write(&shared)
}

/// Write a document with a specific package flavor.
pub fn write_as(doc: &wordcraft_doc::Document, flavor: Flavor) -> Result<Vec<u8>, DocxError> {
    let shared = to_shared_model(doc)?;
    tinta_application_name();
    craft_docx::write_as(&shared, flavor)
}

/// Write a Word package with the already-confirmed loss of radio interactivity.
pub fn write_as_flattening_radios(doc: &wordcraft_doc::Document, flavor: Flavor) -> Result<Vec<u8>, DocxError> {
    let shared = to_shared_model(doc)?;
    let options = craft_docx::WriteOptions { flatten_radio_controls: true, ..Default::default() };
    craft_docx::write_as_with_options(&shared, flavor, options)
}

/// Write a document as a Flat OPC XML file.
pub fn write_flat(doc: &wordcraft_doc::Document) -> Result<Vec<u8>, DocxError> {
    let shared = to_shared_model(doc)?;
    tinta_application_name();
    craft_docx::write_flat(&shared)
}

/// Write a document as Word 2003 XML.
pub fn write_wordml2003(doc: &wordcraft_doc::Document) -> Result<Vec<u8>, DocxError> {
    let shared = to_shared_model(doc)?;
    tinta_application_name();
    craft_docx::write_wordml2003(&shared)
}

/// Draw a chart.
pub fn chart_items(spec: &wordcraft_doc::chart::ChartSpec, theme: &[wordcraft_doc::Rgb], w: f32, h: f32) -> Vec<wordcraft_doc::graphic::GraphicItem> {
    let (Ok(shared_spec), Ok(shared_theme)) = (
        model_bridge::convert_ref::<_, craft_wordmodel::chart::ChartSpec>(spec),
        model_bridge::convert_ref::<_, Vec<craft_wordmodel::props::Rgb>>(theme),
    ) else {
        return Vec::new();
    };
    let shared_items = craft_docx::chart_items(&shared_spec, &shared_theme, w, h);
    model_bridge::convert(shared_items).unwrap_or_else(|e| {
        log::warn!("docx: chart items could not be converted: {e}");
        Vec::new()
    })
}

/// One change to a chart read from a file, made in the chart's own markup so that everything else
/// in it (fills, fonts, the embedded workbook) stays as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartPatch {
    /// A new title; `None` removes it.
    Title(Option<String>),
    /// The legend's place; `None` removes the legend.
    Legend(Option<wordcraft_doc::chart::LegendPos>),
    /// Values on every series, on or off.
    DataLabels(bool),
}

/// Title, legend and data labels of a chart read from a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartLook {
    pub title: Option<String>,
    pub legend: Option<wordcraft_doc::chart::LegendPos>,
    pub data_labels: bool,
}

fn legend_in(p: wordcraft_doc::chart::LegendPos) -> craft_wordmodel::chart::LegendPos {
    use craft_wordmodel::chart::LegendPos as S;
    use wordcraft_doc::chart::LegendPos as L;
    match p {
        L::Right => S::Right,
        L::Left => S::Left,
        L::Top => S::Top,
        L::Bottom => S::Bottom,
    }
}

fn legend_out(p: craft_wordmodel::chart::LegendPos) -> wordcraft_doc::chart::LegendPos {
    use craft_wordmodel::chart::LegendPos as S;
    use wordcraft_doc::chart::LegendPos as L;
    match p {
        S::Right => L::Right,
        S::Left => L::Left,
        S::Top => L::Top,
        S::Bottom => L::Bottom,
    }
}

type KeptParts = std::collections::BTreeMap<String, std::sync::Arc<Vec<u8>>>;

/// What the chart `source` (read from a file, not made by WordCraft) shows, from the document's
/// kept parts; `None` when its part isn't kept or can't be read.
pub fn chart_look(kept: &KeptParts, source: &wordcraft_doc::graphic::Embedded) -> Option<ChartLook> {
    let shared: craft_wordmodel::graphic::Embedded = model_bridge::convert_ref(source).ok()?;
    let f = craft_docx::chart_facts_of(kept, &shared)?;
    Some(ChartLook { title: f.title, legend: f.legend.map(legend_out), data_labels: f.data_labels })
}

/// Apply `patch` to the chart `source`: the object to keep in its place (the change is in a new
/// kept part of `kept`) and what it draws as, `w` × `h` points. `None` when the chart can't be
/// changed this way.
pub fn patch_embedded_chart(
    kept: &mut KeptParts,
    source: &wordcraft_doc::graphic::Embedded,
    patch: &ChartPatch,
    theme: &[wordcraft_doc::Rgb],
    (w, h): (f32, f32),
) -> Option<(wordcraft_doc::graphic::Embedded, Vec<wordcraft_doc::graphic::GraphicItem>)> {
    let shared: craft_wordmodel::graphic::Embedded = model_bridge::convert_ref(source).ok()?;
    let theme: Vec<craft_wordmodel::props::Rgb> = model_bridge::convert_ref(theme).ok()?;
    let edit = match patch {
        ChartPatch::Title(t) => craft_docx::ChartEdit::Title(t.clone()),
        ChartPatch::Legend(p) => craft_docx::ChartEdit::Legend(p.map(legend_in)),
        ChartPatch::DataLabels(on) => craft_docx::ChartEdit::DataLabels(*on),
    };
    let next = craft_docx::edit_embedded_chart(kept, &shared, &edit)?;
    let part = kept.get(&next.refs.iter().find(|r| !r.external && r.kind.ends_with("/chart"))?.target)?;
    let items = craft_docx::chart_part_items(part, &theme, w, h)?;
    Some((model_bridge::convert(next).ok()?, model_bridge::convert(items).ok()?))
}

/// Write a chart part.
pub fn chart_xml(spec: &wordcraft_doc::chart::ChartSpec) -> Vec<u8> {
    let Ok(shared_spec) = model_bridge::convert_ref(spec) else {
        return Vec::new();
    };
    craft_docx::chart_xml(&shared_spec).into_bytes()
}

/// Draw SmartArt.
pub fn smart_art_items(
    spec: &wordcraft_doc::smart_art::SmartArtSpec,
    theme: &[wordcraft_doc::Rgb],
    w: f32,
    h: f32,
) -> Vec<wordcraft_doc::graphic::GraphicItem> {
    let (Ok(shared_spec), Ok(shared_theme)) = (
        model_bridge::convert_ref::<_, craft_wordmodel::smart_art::SmartArtSpec>(spec),
        model_bridge::convert_ref::<_, Vec<craft_wordmodel::props::Rgb>>(theme),
    ) else {
        return Vec::new();
    };
    let shared_items = craft_docx::smart_art_items(&shared_spec, &shared_theme, w, h);
    model_bridge::convert(shared_items).unwrap_or_else(|e| {
        log::warn!("docx: smart art items could not be converted: {e}");
        Vec::new()
    })
}

/// Read bibliography sources from a `b:Sources` file.
pub fn read_sources(bytes: &[u8]) -> Result<Sources, DocxError> {
    let shared = craft_docx::read_sources(bytes)?;
    Ok(Sources { sources: model_bridge::convert(shared.sources).map_err(|e| DocxError::Xml(e.to_string()))?, style: shared.style })
}

/// The font files embedded in the document's font table.
pub fn embedded_fonts(doc: &wordcraft_doc::Document) -> Vec<EmbeddedFont> {
    let mut shared = craft_wordmodel::Document::new();
    shared.passthrough = doc.passthrough.clone();
    craft_docx::embedded_fonts(&shared)
}

/// A `b:Sources` document read into the document model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sources {
    pub sources: Vec<wordcraft_doc::Source>,
    pub style: Option<String>,
}
