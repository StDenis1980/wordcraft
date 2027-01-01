//! Interface languages (#8). Strings in the code stay English and are the lookup keys; the
//! craft-i18n catalogs map them to display text when the UI is drawn. Command ids, document text,
//! file names, the control channel, the CLI and MCP never see translated text, so scripts and
//! agents are unaffected. A string without a translation shows in English, so coverage can grow
//! one entry at a time, and a missing translation never fails a build, a test or a release.
//!
//! The catalogs live in [storytold/craft-i18n](https://github.com/storytold/craft-i18n)
//! (`locales/<locale>/common.tsv` and `wordcraft.tsv`), not in this repository. Tinta Office builds
//! from the fork StDenis1980/craft-i18n, which adds Catalan, Galician, Basque and Lithuanian. `build.rs` embeds
//! them from `CRAFT_I18N_DIR` (CI and releases check out the SHA in `craft-i18n.rev`); without it
//! the build is English only. Lookup, fallback (`pt-br` → `pt` → English, app rows over shared
//! ones), plurals, language names and locale matching are the `craft-i18n` crate's (craft-libs).
//!
//! The `language` setting is `auto` by default: the UI follows the operating system's language
//! (Windows display language, macOS preferred languages, `LANG`/`LC_*` elsewhere) when there is a
//! catalog for it, and English otherwise. File ▸ Options ▸ Interface language picks one by hand.
//!
//! # Adding or changing a translation
//! In craft-i18n: add rows to `locales/<locale>/wordcraft.tsv` (its `docs/integration.md`); they
//! show here once `craft-i18n.rev` moves to a commit that has them. A feature PR here adds the
//! English only.
//!
//! # Adding a language
//! 1. craft-i18n gets `locales/<code>/wordcraft.tsv` and the language's `@id language.name` row.
//! 2. Add one row to [`LANGUAGES`]. Set its `editing_lang` only when `wordcraft-proof` can proof
//!    the language (Polish: `pl-PL`): new documents are then written in it.
//!
//! The Options dropdown and the system-language match pick it up from there.
//!
//! # Looking strings up
//! - [`tl!`](crate::tl) / [`t`]: a string in the current language. [`tr`]: in a given one.
//! - [`tc`] / [`trc`]: worded for a context (`preview`), for text that must fit a tight spot.
//! - [`get`]: one context's translation only, never the plain row (`spacing`'s "Open").
//! - [`location`]: a ribbon location such as `Home › Font`, segment by segment.
//! - [`fmt`]: fill `{name}` placeholders after a lookup; translators may reorder them.
//! - [`fmt_plain`]: [`fmt`] without bidi isolate marks, for text that goes into the document.

use std::cell::Cell;
use std::sync::{LazyLock, OnceLock};

use craft::i18n::I18n;

pub use craft::i18n::{fmt, fmt_plain};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

/// The embedded catalogs, offering exactly the languages in [`LANGUAGES`]. Built on first use;
/// a locale is parsed on its first lookup.
static I18N: LazyLock<std::sync::Arc<I18n>> = LazyLock::new(|| {
    let offered: Vec<&str> = LANGUAGES.iter().map(|l| l.code).collect();
    let (i18n, problems) = I18n::new(crate::tinta_updates::with_words(tinta_catalogs()), &offered);
    problems.iter().for_each(|p| log::warn!("interface catalogs: {p}"));
    std::sync::Arc::new(i18n)
});

/// Tinta Office: the embedded catalogs with this fork's rows and name. The fork's own interface
/// strings (its help and support links, error reports, feedback, the proofing languages it adds),
/// translated per language in `i18n/tinta.tsv` as `code<TAB>English<TAB>translation`, go into each
/// locale's WordCraft catalog in place of a row with the same English; and in a rebranded build
/// every translation that names WordCraft names this build ([`wordcraft_engine::brand`]). Done once,
/// on the catalogs themselves, so the framework's own lookups (the Host's catalogs) see the same
/// words as the app's.
fn tinta_catalogs() -> &'static craft::i18n::Embedded {
    use std::collections::{BTreeMap, HashSet};
    use wordcraft_engine::brand;
    let mut fork: BTreeMap<&'static str, Vec<(&'static str, &'static str)>> = BTreeMap::new();
    for line in include_str!("i18n/tinta.tsv").lines() {
        let mut cells = line.split('\t');
        if let (Some(code), Some(source), Some(translation)) = (cells.next(), cells.next(), cells.next()) {
            fork.entry(code).or_default().push((source, translation));
        }
    }
    let rebrand = |t: &str| if brand::REBRANDED { brand::rebrand(t).into_owned() } else { t.to_owned() };
    let mut out: Vec<(&'static str, &'static str, &'static str)> = Vec::new();
    for &(code, shared, app) in CRAFT_I18N {
        let rows = fork.remove(code).unwrap_or_default();
        if rows.is_empty() && !(brand::REBRANDED && app.contains(brand::UPSTREAM_NAME)) {
            out.push((code, shared, app));
            continue;
        }
        let keys: HashSet<&str> = rows.iter().map(|(source, _)| *source).collect();
        let mut text = String::with_capacity(app.len() + rows.len() * 64);
        for (source, translation) in &rows {
            text.push_str(&format!("\t{source}\t{}\n", rebrand(translation)));
        }
        for line in app.lines() {
            let mut cells = line.splitn(3, '\t');
            match (cells.next(), cells.next(), cells.next()) {
                (Some(""), Some(source), Some(_)) if keys.contains(source) => {}
                (Some(context), Some(source), Some(translation)) if !line.starts_with('#') => {
                    text.push_str(&format!("{context}\t{source}\t{}\n", rebrand(translation)));
                }
                _ => {
                    text.push_str(line);
                    text.push('\n');
                }
            }
        }
        out.push((code, shared, Box::leak(text.into_boxed_str())));
    }
    // A language only the fork translates (none today) has the fork's rows alone.
    for (code, rows) in fork {
        let text: String = rows.iter().map(|(source, translation)| format!("\t{source}\t{}\n", rebrand(translation))).collect();
        out.push((code, "", Box::leak(text.into_boxed_str())));
    }
    Box::leak(out.into_boxed_slice())
}

/// This fork's rows ([`tinta_catalogs`]) by (language, English), for the tests that every offered
/// language has them.
#[cfg(test)]
pub(crate) static FORK_ROWS: LazyLock<std::collections::HashMap<(&'static str, &'static str), &'static str>> = LazyLock::new(|| {
    include_str!("i18n/tinta.tsv")
        .lines()
        .filter_map(|line| {
            let mut cells = line.split('\t');
            Some(((cells.next()?, cells.next()?), cells.next()?))
        })
        .collect()
});

/// The embedded catalogs as the Host carries them: the framework's own words (dialogs, menus, panes) are looked up
/// in the Host's catalogs, so a Host without them shows every framework word in English whatever the language.
/// The same catalogs [`Lang`] resolves in, so a language's [`Lang::craft_lang`] names the same language there.
pub fn catalogs() -> std::sync::Arc<I18n> {
    std::sync::Arc::clone(&I18N)
}

/// The `language` setting that follows the system.
pub const AUTO: &str = "auto";

/// One interface language WordCraft offers: what the app needs beyond the catalogs. Its name and
/// translations come from craft-i18n.
pub struct LangInfo {
    /// BCP 47 code, lowercase (`ja`, `zh-hans`). Also the `language` setting's value and the
    /// craft-i18n locale.
    pub code: &'static str,
    /// Which CJK interface face comes first (Chinese text wants the Chinese face).
    pub prefer_hans: bool,
    /// The language (BCP 47) new blank documents are written in with this interface, for
    /// languages WordCraft can proof; `None` keeps WordCraft's default, US English.
    pub editing_lang: Option<&'static str>,
}

/// The languages WordCraft offers, when their catalogs are embedded. English first: it is the
/// fallback and the source language.
pub static LANGUAGES: [LangInfo; 36] = [
    LangInfo { code: "en", prefer_hans: false, editing_lang: None },
    // Simplified Chinese; `zh`, `zh-CN`, `zh-SG` and `zh-Hans-*` resolve here (the crate's matching).
    LangInfo { code: "zh-hans", prefer_hans: true, editing_lang: None },
    // Traditional Chinese (Taiwan vocabulary); `zh-TW`, `zh-HK`, `zh-MO` and `zh-Hant-*` resolve here.
    LangInfo { code: "zh-hant", prefer_hans: true, editing_lang: None },
    LangInfo { code: "ja", prefer_hans: false, editing_lang: None },
    LangInfo { code: "ko", prefer_hans: false, editing_lang: None },
    LangInfo { code: "uk", prefer_hans: false, editing_lang: Some("uk-UA") },
    // Spanish, neutral across Spain and Latin America; `es-ES`, `es-MX`, `es-419` … resolve here.
    // No fixed editing language: new documents are written in the region's Spanish
    // (`Session::region_spanish`), like English.
    LangInfo { code: "es", prefer_hans: false, editing_lang: None },
    // Brazilian Portuguese; `pt-BR` and `pt-BR-*` resolve here.
    LangInfo { code: "pt-br", prefer_hans: false, editing_lang: Some("pt-BR") },
    // Tinta Office: European Portuguese, for Vilna OS. Its catalogs are in this fork's craft-i18n
    // (AI-made, not yet reviewed by a native speaker). `pt`, `pt-PT` and every other non-Brazilian
    // Portuguese locale resolve here ([`lang_from_tag`]). New documents are written in `pt-PT`:
    // craft-proof hyphenates and checks grammar for it, and spells from the `pt-pt` Language pack
    // (Options › Language; the dictionary's licence keeps it out of the packages).
    LangInfo { code: "pt-pt", prefer_hans: false, editing_lang: Some("pt-PT") },
    // Serbian, Cyrillic script (the default per BCP 47 when no script is given); `sr`, `sr-RS`,
    // `sr-Cyrl-*` resolve here.
    LangInfo { code: "sr", prefer_hans: false, editing_lang: None },
    // Serbian, Latin script; `sr-Latn-*` resolves here; a script is never
    // crossed, so Latin Serbian never shows Cyrillic.
    LangInfo { code: "sr-latn", prefer_hans: false, editing_lang: None },
    // Polish; `pl`, `pl-PL` and `pl_PL.UTF-8` resolve here. WordCraft proofs Polish (spelling,
    // grammar, hyphenation), so new documents are written in Polish with this interface.
    LangInfo { code: "pl", prefer_hans: false, editing_lang: Some("pl-PL") },
    LangInfo { code: "cs", prefer_hans: false, editing_lang: Some("cs-CZ") },
    LangInfo { code: "et", prefer_hans: false, editing_lang: None },
    // German, neutral across Germany, Austria and Switzerland; `de`, `de-DE`, `de-AT`, `de-CH` …
    // resolve here.
    LangInfo { code: "de", prefer_hans: false, editing_lang: None },
    // Russian; `ru`, `ru-RU`, `ru_RU.UTF-8` and other regions resolve here.
    LangInfo { code: "ru", prefer_hans: false, editing_lang: None },
    LangInfo { code: "tr", prefer_hans: false, editing_lang: Some("tr-TR") },
    // Italian; `it-IT`, `it-CH` and `it-*` resolve here. New documents are written in
    // Italian: `wordcraft-proof` checks it (`ProofLang::It`).
    LangInfo { code: "it", prefer_hans: false, editing_lang: Some("it-IT") },
    // Hungarian; `hu`, `hu-HU` and `hu_HU.UTF-8` resolve here.
    LangInfo { code: "hu", prefer_hans: false, editing_lang: None },
    // French; `fr`, `fr-FR`, `fr_CA` and other regions resolve here.
    LangInfo { code: "fr", prefer_hans: false, editing_lang: None },
    // Bulgarian; `bg`, `bg-BG` and `bg_BG.UTF-8` resolve here.
    LangInfo { code: "bg", prefer_hans: false, editing_lang: None },
    // Vietnamese; `vi`, `vi-VN` and `vi_VN.UTF-8` resolve here.
    LangInfo { code: "vi", prefer_hans: false, editing_lang: None },
    // Swedish; sv, sv-SE, sv-FI and sv_SE.UTF-8 resolve here.
    LangInfo { code: "sv", prefer_hans: false, editing_lang: None },
    // Croatian; `hr`, `hr-HR` and `hr_HR.UTF-8` resolve here.
    LangInfo { code: "hr", prefer_hans: false, editing_lang: None },
    // Dutch; `nl`, `nl-NL`, `nl-BE` and `nl_NL.UTF-8` resolve here.
    LangInfo { code: "nl", prefer_hans: false, editing_lang: None },
    // Danish; `da`, `da-DK` and `da_DK.UTF-8` resolve here.
    LangInfo { code: "da", prefer_hans: false, editing_lang: None },
    // Romanian; `ro`, `ro-RO`, `ro_RO.UTF-8` and `ro-MD` resolve here.
    LangInfo { code: "ro", prefer_hans: false, editing_lang: None },
    // Arabic (Modern Standard); `ar` and every `ar-*` locale (`ar-MA`, `ar-EG`, `ar-SA` …) resolve
    // here. Right to left: see [`RTL_LANGUAGES`] and [`Lang::rtl`].
    LangInfo { code: "ar", prefer_hans: false, editing_lang: None },
    // Slovenian; `sl`, `sl-SI` and `sl_SI.UTF-8` resolve here.
    LangInfo { code: "sl", prefer_hans: false, editing_lang: None },
    // Tinta Office: Lithuanian, for Vilna OS. Its catalog is in this fork's craft-i18n; `lt`,
    // `lt-LT` and `lt_LT.UTF-8` resolve here.
    LangInfo { code: "lt", prefer_hans: false, editing_lang: None },
    // Tinta Office: Spain's other official languages. Their catalogs are in this fork's craft-i18n
    // (StDenis1980/craft-i18n, offered upstream too). `ca-ES`, `ca-AD`, `ca-ES-valencia`, `gl-ES`,
    // `eu-ES` … resolve here.
    LangInfo { code: "ca", prefer_hans: false, editing_lang: Some("ca-ES") },
    // Tinta Office: Valencian, for Vilna OS (AI-made, not yet reviewed by a native speaker);
    // `ca_ES@valencia`, `ca-ES-valencia` and `ca-valencia` resolve here ([`lang_from_tag`]).
    LangInfo { code: "ca-valencia", prefer_hans: false, editing_lang: Some("ca-ES-valencia") },
    LangInfo { code: "gl", prefer_hans: false, editing_lang: Some("gl-ES") },
    LangInfo { code: "eu", prefer_hans: false, editing_lang: Some("eu-ES") },
    // Bosnian, Latin script; `bs`, `bs-BA`, `bs_BA.UTF-8` and `bs-Latn-BA` resolve here. Cyrillic
    // Bosnian (`bs-Cyrl-*`) has no catalog, so it stays in English.
    LangInfo { code: "bs", prefer_hans: false, editing_lang: None },
    // Hindi, Devanagari script; `hi`, `hi-IN` and `hi_IN.UTF-8` resolve here. WordCraft doesn't proof
    // Hindi yet, so it doesn't set the language of new documents.
    LangInfo { code: "hi", prefer_hans: false, editing_lang: None },
];

/// Interface languages written right to left. Their catalogs are written in typing order and
/// egui's text layout orders each line itself, so the lookups return them as they are; the window
/// is mirrored ([`crate::rtl`]).
const RTL_LANGUAGES: [&str; 1] = ["ar"];

/// A language the UI can be shown in: English, or an offered language whose catalogs are embedded.
#[derive(Clone, Copy)]
pub struct Lang {
    lang: craft::i18n::Lang,
    /// The catalogs it is looked up in: the embedded ones ([`I18N`]), or a test fixture's.
    catalogs: Option<&'static I18n>,
}

impl std::fmt::Debug for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lang({})", self.code())
    }
}

impl PartialEq for Lang {
    fn eq(&self, other: &Self) -> bool {
        self.code() == other.code()
    }
}

impl Eq for Lang {}

impl Lang {
    pub const EN: Lang = Lang { lang: craft::i18n::Lang::EN, catalogs: None };

    /// The pseudo locale: every looked-up string comes back marked `⟦…⟧`, so the audit can tell
    /// text that skipped translation. It resolves in the embedded catalogs ([`I18N`]).
    #[cfg(test)]
    pub(crate) const PSEUDO: Lang = Lang { lang: craft::i18n::Lang::PSEUDO, catalogs: None };

    fn i18n(self) -> &'static I18n {
        self.catalogs.unwrap_or_else(|| &**LazyLock::force(&I18N))
    }

    fn info(self) -> Option<&'static LangInfo> {
        let code = self.code();
        LANGUAGES.iter().find(|l| l.code == code)
    }

    /// The framework language this one is bound as, for the host.
    pub fn craft_lang(self) -> craft::i18n::Lang {
        self.lang
    }

    pub fn code(self) -> &'static str {
        self.i18n().code(self.lang)
    }

    /// The language's name in itself (its `@id language.name` row), shown in the Options dropdown.
    pub fn name(self) -> &'static str {
        self.i18n().name(self.lang)
    }

    /// Whether the interface is written right to left. Its translations come back from the lookups
    /// as written, in typing order (see [`RTL_LANGUAGES`]).
    pub fn rtl(self) -> bool {
        RTL_LANGUAGES.contains(&self.code())
    }

    pub fn prefers_hans(self) -> bool {
        self.info().is_some_and(|l| l.prefer_hans)
    }

    pub fn prefers_korean(self) -> bool {
        self.code() == "ko"
    }

    pub fn prefers_hant(self) -> bool {
        self.code() == "zh-hant"
    }

    /// The language new blank documents are written in with this interface ([`LangInfo::editing_lang`]).
    pub fn editing_lang(self) -> Option<&'static str> {
        self.info().and_then(|l| l.editing_lang)
    }

    /// Is the interface written in CJK script (its own name is), so it needs a CJK face?
    pub fn uses_cjk(self) -> bool {
        self.name().chars().any(|c| ('\u{2E80}'..='\u{9FFF}').contains(&c) || ('\u{AC00}'..='\u{D7AF}').contains(&c))
    }

    /// A language by its exact code (any case): one of [`LANGUAGES`] whose catalogs are embedded.
    pub fn from_code(code: &str) -> Option<Lang> {
        let info = LANGUAGES.iter().find(|l| l.code.eq_ignore_ascii_case(code))?;
        I18N.from_code(info.code).map(|lang| Lang { lang, catalogs: None })
    }

    /// Resolve the `language` setting: a language code, or [`AUTO`] (and anything unknown, e.g. a
    /// code from a newer version) to follow the system.
    ///
    /// In tests `pseudo` selects the marking locale, so the audit drives it through the setting
    /// like any other language; it is never a registered code ([`Lang::from_code`]).
    pub fn from_pref(pref: &str) -> Lang {
        #[cfg(test)]
        if pref == "pseudo" {
            return Lang::PSEUDO;
        }
        Lang::from_code(pref).unwrap_or_else(system_lang)
    }

    /// Every language the interface can be shown in: [`LANGUAGES`] in order, those with embedded
    /// catalogs (English only in a build without craft-i18n).
    pub fn all() -> impl Iterator<Item = Lang> {
        LANGUAGES.iter().filter_map(|l| Lang::from_code(l.code))
    }

    /// Every registered language in the order a picker lists them: English first (the source
    /// language and the fallback), then the rest by their own name with accents folded, so
    /// Čeština sits under C rather than after Z. Names in other scripts follow the Latin ones in
    /// code point order: Greek, Cyrillic, Arabic, Devanagari, then the CJK languages.
    pub fn for_picker() -> Vec<Lang> {
        let mut rest: Vec<Lang> = Lang::all().filter(|l| l.code() != Lang::EN.code()).collect();
        rest.sort_by_cached_key(|l| name_sort_key(l.name()));
        std::iter::once(Lang::EN).chain(rest).collect()
    }
}

/// The canonical `language` setting for user input: [`AUTO`] or a registered code (any case).
/// `None` for anything else, so callers keep the current setting.
pub fn normalize_pref(pref: &str) -> Option<&'static str> {
    if pref.eq_ignore_ascii_case(AUTO) {
        return Some(AUTO);
    }
    Lang::from_code(pref).map(Lang::code)
}

/// Portuguese other than Brazil's (`pt`, `pt-PT`, `pt_AO.UTF-8`): Tinta Office's European
/// Portuguese catalog (`pt-pt`), rather than `pt-br` as the crate's matching would pick for `pt`.
fn non_brazilian_portuguese(tag: &str) -> bool {
    let tag = tag.trim().to_ascii_lowercase();
    let mut parts = tag.split(['.', '@']).next().unwrap_or("").split(['-', '_']);
    parts.next() == Some("pt") && !parts.any(|p| p == "br")
}

/// Valencian as glibc (`ca_ES.UTF-8@valencia`) or BCP 47 (`ca-ES-valencia`) names it. The crate's
/// matching drops a glibc modifier and has no variant fallback, so it would pick Catalan.
fn valencian(tag: &str) -> bool {
    let tag = tag.trim().to_ascii_lowercase();
    let (base, modifier) = tag.split_once('@').map_or((tag.as_str(), ""), |(b, m)| (b, m));
    let mut parts = base.split('.').next().unwrap_or("").split(['-', '_']);
    parts.next() == Some("ca") && (modifier.split('.').next() == Some("valencia") || parts.any(|p| p == "valencia"))
}

/// The registered language for a locale tag such as `ja_JP.UTF-8` or `zh-Hant-TW`; `None` when
/// there is no catalog for it. `C`/`POSIX` mean English.
pub fn lang_from_tag(tag: &str) -> Option<Lang> {
    if non_brazilian_portuguese(tag) {
        return Lang::from_code("pt-pt");
    }
    if valencian(tag) {
        return Lang::from_code("ca-valencia");
    }
    I18N.match_tag(tag).and_then(|lang| Lang::from_code(I18N.code(lang)))
}

/// The first of the system's preferred languages WordCraft has, in the user's order: someone
/// who prefers French, then Japanese, gets Japanese rather than English.
pub fn first_supported<'a>(tags: impl IntoIterator<Item = &'a str>) -> Option<Lang> {
    tags.into_iter().find_map(lang_from_tag)
}

/// The system language (looked up once). English when it can't be determined or isn't supported.
pub fn system_lang() -> Lang {
    // Tests drive the UI by its English labels whatever the machine's language is.
    if cfg!(test) {
        return Lang::EN;
    }
    static SYSTEM: OnceLock<Lang> = OnceLock::new();
    *SYSTEM.get_or_init(detect_system_lang)
}

fn detect_system_lang() -> Lang {
    // An explicit override, then the platform's preferred UI languages (Windows display language,
    // macOS preferred languages, `LC_ALL`/`LC_MESSAGES`/`LANG` on Unix, the browser on the web).
    if let Some(l) = std::env::var("WORDCRAFT_LANGUAGE").ok().and_then(|v| lang_from_tag(&v)) {
        return l;
    }
    let tags: Vec<String> = sys_locale::get_locales().take(16).collect();
    first_supported(tags.iter().map(String::as_str)).unwrap_or(Lang::EN)
}

/// The system region (#838): it picks the paper File › New starts on, the default measurement
/// unit and the decimal separator, independently of the interface language (an English
/// interface in Germany still gets A4 and centimetres). `en-US` in tests.
pub fn system_region() -> wordcraft_engine::Region {
    if cfg!(test) {
        return wordcraft_engine::Region::default();
    }
    // craft-i18n reads the platform's own settings (locale variables, the OS's region and
    // paper); the engine's region carries the same answers.
    let system = craft::i18n::Region::system();
    let mut region = wordcraft_engine::Region::from_tag(&system.numbers);
    region.letter = Some(system.paper == craft::i18n::Paper::Letter);
    region.inches = Some(system.measurement == craft::i18n::Measurement::Us);
    // A customised decimal mark (Windows, macOS) is the one lengths are written with, as the
    // framework's number fields already read it.
    region.decimal_mark = system.decimal;
    region
}

thread_local! {
    // Per thread: parallel test harnesses must not change each other's language.
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::EN) };
}

/// Bind the language the UI is drawn in: the per-thread view that [`t`] and the other lookups
/// read. The app calls it every frame from its setting and rebuilds its Host for the same
/// language; a language already bound (same catalogs) changes nothing.
pub fn apply_language(lang: Lang) {
    let bound = CURRENT.get();
    let catalogs = |l: Lang| l.catalogs.map(|c| c as *const I18n);
    if bound.lang == lang.lang && catalogs(bound) == catalogs(lang) {
        return;
    }
    CURRENT.set(lang);
}

/// The language the UI is drawn in.
pub fn current() -> Lang {
    CURRENT.get()
}

/// The contextual tab has an existing saved/control-channel identity. Keep it separate from
/// the source text displayed to users, so saved layouts and ui.tab calls keep working.
fn display_source(source: &str) -> &str {
    if source == "SmartArt Design" { "Diagram Design" } else { source }
}

/// Does `lang` have a translation for this string? (English never does: it is the source.)
pub fn has(lang: Lang, s: &str) -> bool {
    let s = display_source(s);
    lang.i18n().get(lang.lang, "", s).is_some()
}

/// `s` in the current language ([`tr`] with [`current`]).
pub fn t(s: &str) -> &str {
    tr(current(), s)
}

/// A count's wording in the current language: `one` and `other` are the English forms with `{n}`
/// for the count, and the key of the catalog's `@plural` row, which gives each form the language
/// has (Russian's 2, 5 and 21 differ).
pub fn tn(n: u64, one: &str, other: &str) -> String {
    let lang = current();
    lang.i18n().trn(lang.lang, n, one, other)
}

/// `s` in the current language as worded for `context` (`preview`, `template`), falling back to
/// the plain translation and then to English.
pub fn tc<'a>(context: &str, s: &'a str) -> &'a str {
    trc(current(), context, s)
}

/// [`tc`] in a given language.
pub fn trc<'a>(lang: Lang, context: &str, s: &'a str) -> &'a str {
    let s = display_source(s);
    branded(lang.i18n().tc(lang.lang, context, s))
}

/// `s`'s translation for `context` in the current language, with no fallback to the plain row
/// or English: for a word whose plain translation means something else here (the "Open"
/// paragraph-spacing preset is not the file verb).
pub fn get<'a>(context: &str, s: &'a str) -> Option<&'a str> {
    let s = display_source(s);
    let lang = current();
    lang.i18n().get(lang.lang, context, s).map(branded)
}

/// `s` in `lang`; strings without a translation come back unchanged.
pub fn tr(lang: Lang, s: &str) -> &str {
    let s = display_source(s);
    branded(lang.i18n().t(lang.lang, s))
}

/// `s` with the product name of this build ([`wordcraft_engine::brand`]): English source strings
/// name WordCraft (the catalogs are rebranded when they load, [`tinta_catalogs`]), so a rebranded
/// build keeps one rebranded copy of each English string that names the product.
fn branded(s: &str) -> &str {
    use wordcraft_engine::brand;
    if !brand::REBRANDED || !s.contains(brand::UPSTREAM_NAME) {
        return s;
    }
    static SEEN: OnceLock<std::sync::Mutex<std::collections::HashMap<String, &'static str>>> = OnceLock::new();
    let mut seen = SEEN.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // The interface's own strings are a fixed set, so this holds at most one copy of each.
    seen.entry(s.to_owned()).or_insert_with(|| Box::leak(brand::rebrand(s).into_owned().into_boxed_str()))
}

/// A style's name as the interface shows it: built-in styles (`Normal`, `Heading 2`, `TOC 3`) in
/// the current language, styles the author made exactly as named. Display only: the document,
/// commands and saved files keep the English name.
pub fn style_name(style: &wordcraft_doc::Style) -> String {
    if style.builtin { builtin_style_name(&style.name) } else { style.name.clone() }
}

/// A built-in style's English name in the current language; numbered families go through one
/// template each (`Heading {n}`), and names without a translation stay English.
pub fn builtin_style_name(name: &str) -> String {
    let direct = t(name);
    if direct != name {
        return direct.to_string();
    }
    for (prefix, template) in [("Heading ", "Heading {n}"), ("TOC ", "TOC {n}"), ("Index ", "Index {n}")] {
        if let Some(n) = name.strip_prefix(prefix)
            && !n.is_empty()
            && n.chars().all(|c| c.is_ascii_digit())
        {
            return fmt(t(template), &[("n", n)]);
        }
    }
    name.to_string()
}

/// A ribbon location (`Home › Font`) in the current language, segment by segment. A
/// right-to-left language reads it from the right, so the mark points left.
pub fn location(loc: &str) -> String {
    let segments: Vec<&str> = loc.split(" › ").map(t).collect();
    segments.join(if current().rtl() { " ‹ " } else { " › " })
}

/// A label with an action after a fixed English prefix, e.g. `Undo Typing`: both parts translated
/// where the catalog has them.
pub fn prefixed(prefix: &str, rest: &str) -> String {
    if rest.is_empty() {
        return t(prefix).to_string();
    }
    fmt(t(&format!("{prefix} {{action}}")), &[("action", t(rest))])
}

/// A test language whose WordCraft catalog is `source` (catalog format), so tests of lookup code
/// don't depend on the embedded catalogs' wording. `code` selects code-specific rules such as
/// Turkish casing.
#[cfg(test)]
pub(crate) fn fixture_lang(code: &'static str, source: &'static str) -> Lang {
    let embedded: &'static craft::i18n::Embedded = Box::leak(Box::new([(code, "", source)]));
    let (i18n, _) = I18n::new(embedded, &[code]);
    let i18n: &'static I18n = Box::leak(Box::new(i18n));
    let lang = i18n.from_code(code).unwrap_or(craft::i18n::Lang::EN);
    Lang { lang, catalogs: Some(i18n) }
}

/// Installs a Host over a one-locale catalog whose WordCraft rows are `source`, binds that
/// language, and returns it. A fixture's language index belongs to its own `I18n`, so the Host
/// the framework reads must be built over that same catalog.
#[cfg(test)]
pub(crate) fn fixture_host(ctx: &egui::Context, code: &'static str, source: &'static str) -> Lang {
    let embedded: &'static craft::i18n::Embedded = Box::leak(Box::new([(code, "", source)]));
    let (i18n, _) = I18n::new(embedded, &[code]);
    let shared: &'static std::sync::Arc<I18n> = Box::leak(Box::new(std::sync::Arc::new(i18n)));
    let lang = shared.from_code(code).unwrap_or(craft::i18n::Lang::EN);
    install_test_host(ctx, std::sync::Arc::clone(shared), lang);
    let lang = Lang { lang, catalogs: Some(&**shared) };
    apply_language(lang);
    lang
}

/// Installs a Host over the embedded catalogs, speaking English: the Host a test of
/// [`Lang::EN`], [`Lang::PSEUDO`] or an embedded language binds its language on.
#[cfg(test)]
pub(crate) fn embedded_host(ctx: &egui::Context) {
    install_test_host(ctx, catalogs(), craft::i18n::Lang::EN);
}

#[cfg(test)]
fn install_test_host(ctx: &egui::Context, i18n: std::sync::Arc<I18n>, lang: craft::i18n::Lang) {
    craft::host::Host::builder(craft::host::AppInfo { id: "wordcraft", name: "WordCraft", version: "0" }).i18n(i18n).lang(lang).install(ctx);
}

/// For a test that needs the embedded catalogs: `false`, with a note, when none were embedded
/// (`CRAFT_I18N_DIR` unset), so the test can skip; the interface is then English only.
#[cfg(test)]
pub(crate) fn catalogs_embedded() -> bool {
    if CRAFT_I18N.is_empty() {
        eprintln!("skipped: built without craft-i18n (CRAFT_I18N_DIR); the interface is English only");
    }
    !CRAFT_I18N.is_empty()
}

#[cfg(test)]
mod audit;
#[cfg(test)]
mod tests;

/// `name` lowercased with the Latin accents that occur in language names folded away, so a
/// byte-wise sort reads alphabetically. Other scripts are left as they are.
fn name_sort_key(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'è'..='ë' | 'ē' | 'ě' | 'ę' | 'ế' | 'ệ' => 'e',
            'ì'..='ï' | 'ī' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò'..='ö' | 'ø' | 'ő' => 'o',
            'ś' | 'š' => 's',
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod picker_order_tests {
    use super::*;

    #[test]
    fn picker_lists_english_first_then_names_alphabetically() {
        let order = Lang::for_picker();
        assert_eq!(order.first().map(|l| l.code()), Some(Lang::EN.code()));
        assert_eq!(order.len(), Lang::all().count());
        let keys: Vec<String> = order[1..].iter().map(|l| name_sort_key(l.name())).collect();
        assert!(keys.windows(2).all(|w| w[0] <= w[1]), "{keys:?}");
        assert_eq!(name_sort_key("Čeština"), "cestina");
        assert_eq!(name_sort_key("Türkçe"), "turkce");
    }
}
