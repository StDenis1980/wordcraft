# Tinta Office spelling dictionaries

Tinta Texto ships Hunspell spelling dictionaries for the languages of Spain and for Ukrainian, so
spelling works right after installation, with nothing else to download. They are not part of the
source tree: `fetch.sh` (Linux, macOS) and `fetch.ps1` (Windows) download the files listed in
[`sources.tsv`](sources.tsv), each pinned to a commit and checked against its SHA-256, and the
packaging scripts put them in the app's `dictionaries` folder:

| Package | Folder |
|---|---|
| Windows MSI and portable zip | `dictionaries\` next to `wordcraft.exe` |
| .deb, .rpm, .tar.gz, AppImage | `/usr/share/wordcraft/dictionaries/` (`share/wordcraft/dictionaries` beside `bin`) |
| macOS app | `Tinta Texto.app/Contents/Resources/dictionaries/` |

At start-up the app copies each of them, with its accepted words (`tinta-words/`) and the
fork's hyphenation patterns, into a Language pack in the suite's packs folder
(`<font store>/language-packs/<locale>`, `crates/engine/src/tinta_packs.rs`): proofing then reads
them as it reads any pack, and File › Options › Language lists them. A pack is written again only
when the shipped files change; a pack of the same language installed from the store is left alone,
and one the person removed stays removed. A dictionary the user installs in their own dictionary
folder (File › Options › Proofing, and `WORDCRAFT_DICTIONARIES`) is still searched first. A
language whose dictionary is missing simply has no spelling marks.

## The dictionaries and their licences

Each dictionary is a separate work under its own licence, distributed unchanged next to the app
(an aggregate, not a combined work): the app is MIT/Apache-2.0 and reads the files at run time.
The licence texts and the original readme files are in `licences/`; the files themselves are the
form their authors publish and edit, and their sources are listed below.

| File | Language | Source | Licence |
|---|---|---|---|
| `es_ES.aff`, `es_ES.dic` | Spanish (Spain) | RLA-ES, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/es) | GPL-3.0+, LGPL-3.0+ or MPL-1.1+, at your option |
| `ca.aff`, `ca.dic` | Catalan (central standard) | Softcatalà, by Jaume Ortolà, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/ca) | LGPL-2.1+ or GPL-2.0+, at your option |
| `ca-valencia.aff`, `ca-valencia.dic` | Valencian (text marked Catalan (Valencian), `ca-ES-valencia`) | Softcatalà, by Jaume Ortolà, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/ca) | LGPL-2.1+ or GPL-2.0+, at your option |
| `gl_ES.aff`, `gl_ES.dic` | Galician | Proxecto Trasno, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/gl) | GPL-3.0 |
| `uk_UA.aff`, `uk_UA.dic` | Ukrainian | [dict_uk](https://github.com/brown-uk/dict_uk) by Andriy Rysin and contributors, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/uk_UA) | MPL-1.1 |
| `eu.aff`, `eu.dic` | Basque | Xuxen ([xuxen.eus](https://xuxen.eus)), as packaged by [wooorm/dictionaries](https://github.com/wooorm/dictionaries/tree/main/dictionaries/eu) | GPL-2.0 |

Licence texts: `MPL-1.1.txt`, `GPL-2.0.txt`, `GPL-3.0.txt`, `LGPL-2.1.txt`, `LGPL-3.0.txt`.

## Fonts

Spanish public administrations set many documents in Noto Sans, which few computers have. Without
it another font stands in, whose lines are about 18% lower and 5% narrower, so the text moves up and
documents end a page early (measured on 18 forms from the Balearic government against Word's PDFs).
So the pack also carries Noto Sans in `fonts/`, which the app reads like an installed font
(`crates/fonts/src/fontdb/tinta_dirs.rs`; it isn't installed in the system):

| File | Font | Source | Licence |
|---|---|---|---|
| `fonts/NotoSans-VF.ttf`, `fonts/NotoSans-Italic-VF.ttf` | Noto Sans (variable: every weight and width, upright and italic) | The Noto Project Authors, from [google/fonts](https://github.com/google/fonts/tree/main/ofl/notosans) | OFL-1.1 (`licences/OFL-NotoSans.txt`) |

The app also reads the fonts Microsoft Office downloads on demand (Aptos and others), which Office
keeps in its own cache without installing them, from where they are.

## The extra pack (separate download)

French, Romanian, Lithuanian, Polish, Italian, Czech, German and Portuguese (Brazil) are a separate download of
about 24 MB, so the main pack stays small. [`sources-extra.tsv`](sources-extra.tsv) lists them the same
way; `fetch.sh DEST sources-extra.tsv` (Windows: `fetch.ps1 -Dest DEST -Manifest
sources-extra.tsv`) fills a folder, and the Windows release script (`tinta-build-release.ps1` in
the PDF fork, `packaging/windows`) zips it as the release file `tinta-texto-dictionaries-extra.zip`,
listed in `SHA256SUMS.txt` with the installers. Unzipped into the program's `dictionaries` folder
(the portable zip's, or `C:\Program Files\Tinta Office\Tinta Texto\dictionaries` as an administrator), the
languages become Language packs at the next start, like the shipped ones
(`crates/engine/src/tinta_packs.rs`), and work without a network. Where the program's folder can't
be written (the Flatpak, `/usr/share`), the same languages download in File › Options › Language.

German is LibreOffice's `de_DE_frami` (igerman98 with additions), saved as `de_DE`: it builds
compound words (`Rechnungsnummer`, `Krankenversicherungskarte`) from parts the dictionary marks,
which the spelling engine reads. Swiss German (`de-CH`, `de-LI`) writes `ss` for `ß`, so it reads
`de_CH_frami`, saved as `de_CH`: the same rules with Swiss spelling (`Strasse`, `Fussball`).

Czech and Romanian hyphenation patterns are GPL-2, so the app can't bundle them as it bundles the
other languages' (`assets/hyphenation`); the pack carries LibreOffice's `hyph_cs_CZ.dic` and
`hyph_ro_RO.dic`, which Texto converts to the Czech and Romanian packs' patterns (their first
level, in UTF-8) when it writes the packs.

| File | Language | Source | Licence |
|---|---|---|---|
| `fr.aff`, `fr.dic` | French | Grammalecte's dictionary (Olivier R.), as packaged by [wooorm/dictionaries](https://github.com/wooorm/dictionaries/tree/main/dictionaries/fr) | MPL-2.0 |
| `ro_RO.aff`, `ro_RO.dic` | Romanian | rospell (Lucian Constantin), from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/ro) | GPL-2.0, LGPL-2.1 or MPL-1.1, at your option |
| `lt_LT.aff`, `lt_LT.dic` | Lithuanian | [ispell-lt](https://github.com/ispell-lt/ispell-lt) by Albertas Agejevas and contributors, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/lt_LT) | BSD-3-Clause |
| `pl_PL.aff`, `pl_PL.dic` | Polish | [sjp.pl](https://sjp.pl), from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/pl_PL) | GPL, LGPL, MPL, Apache-2.0 or CC BY-SA, at your option |
| `it_IT.aff`, `it_IT.dic` | Italian | Italian dictionary project, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/it_IT) | GPL-3.0 |
| `cs_CZ.aff`, `cs_CZ.dic` | Czech | Czech dictionary (from csTeX), from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/cs_CZ) | GPL-2.0 |
| `pt_BR.aff`, `pt_BR.dic` | Portuguese (Brazil) | VERO by Raimundo Santos Moura, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/pt_BR) (readme: `licences/pt-BR-README.txt`) | MPL-2.0 as recorded in craft-i18n's `language-data/manifest.toml` (the readme names the LGPL-3.0 and the "Mozilla Public License" without a version) |
| `de_DE.aff`, `de_DE.dic` | German (Germany, Austria) | `de_DE_frami`: igerman98 by Björn Jacke, extended by Franz Michael Baumann, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/de) | GPL-2.0 or GPL-3.0 |
| `de_CH.aff`, `de_CH.dic` | German (Switzerland, Liechtenstein) | `de_CH_frami`: the same, with Swiss spelling, from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries/tree/master/de) | GPL-2.0 or GPL-3.0 |
| `hyph_cs_CZ.dic`, `hyph_ro_RO.dic` | Czech and Romanian hyphenation | Pavel Janík's conversion of the csTeX patterns; rospell's patterns (Adrian Stoica, Lucian Constantin); both from [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries) | GPL-2.0 (or later for Romanian) |

Portuguese (Portugal) has no dictionary here: LibreOffice's `pt_PT` is GPL-2.0, LGPL-2.1 or MPL-1.1 (craft-i18n lists it as download-only), which the Craft licence list doesn't allow. `pt-PT` text is checked after installing the `pt-pt` Language pack in File › Options › Language; its hyphenation is the built-in Portuguese one.

The extra pack carries its own copies of the licence texts it needs, so it stands alone.

## Tinta's own word lists

`tinta-words/<lang>.txt` (es, ca, gl, eu, uk) hold the words Tinta Texto's users suggested with
"Send them automatically" and Tinta's server accepted (each added by at least 5 installations, 10
for Spanish, and listed by the English Wiktionary in that language). The fetch scripts copy them
beside the dictionaries as `tinta-words-<lang>.txt`, and the spelling check accepts their words in
that language (crate `proof`, module `tinta_words`). They are lists of words, released as CC0 1.0.
Before a release, `update-tinta-words.sh` refreshes them from the server; review the diff (a word
reported as wrong is rejected on the server and drops out at the next refresh) and commit it.

## Updating

Change the commit in the URLs of `sources.tsv`, then the SHA-256 column (`sha256sum` of each
downloaded file), and run the check with the new files:

```sh
packaging/dictionaries/fetch.sh /tmp/dicts
TINTA_DICTIONARIES_DIR=/tmp/dicts cargo test -p wordcraft-proof --test tinta_dictionaries -- --include-ignored
```
