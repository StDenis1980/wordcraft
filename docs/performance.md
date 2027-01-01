# Large-document performance baseline

Measured 2026-12-24 on a 4-core cloud container (release build of `wordcraft-cli` and the `typing_bench` example, one run each, no GPU), on synthetic `.docx` files made by one script: per chapter a heading, four paragraphs of 70 words (one with a footnote), a 6 × 4 table on every second chapter and a small picture on every third. Fonts are the fallback set, so the page counts are Texto's own. These numbers are a baseline to compare a change against, not a promise for other machines.

| Document | Pages | Blocks | Open and lay out (`info`) | Save `.docx` | Export PDF | Peak memory (open + layout) | Per keystroke in the middle (`typing_bench`) |
|---|---|---|---|---|---|---|---|
| 125 chapters | 99 | 793 | 0.6 s | 0.11 s | 0.5 s | 85 MB | 17 ms |
| 400 chapters | 316 | 2,534 | 2.0 s | 0.34 s | 1.5 s | 190 MB | 89 ms |
| 1250 chapters | 985 | 7,917 | 6.7 s | 1.0 s | 4.8 s | 518 MB | 301 ms |

Reading:

- Open, save and PDF export grow about in line with the page count. Save is cheap, since it works from the model, not the layout.
- Memory is about 0.5 MB per page once laid out, and 150 MB for a 985-page file with no layout (open and save only).
- A keystroke costs a second pagination pass of the whole document. The paragraph cache makes it about 19 times cheaper than the first layout, but it still grows faster than the page count (17 → 89 → 301 ms for 99 → 316 → 985 pages), so a 1000-page document types visibly late (300 ms), and one of 300 pages is borderline (about 90 ms).

## Where a keystroke goes

A call-graph profile (`valgrind --tool=callgrind`) of the cost that grows with the number of keystrokes, on the 316-page file, with every paragraph cached, shows no single hot spot. The pass visits every paragraph and builds its cache key, and that is where the time goes:

- `StyleSheet::resolve_para_in` and `para_style_props_over`: about 41% of a keystroke. Each paragraph's style chain is merged and cloned again on every pass (`ParaProps::clone` and `overlay` about 20%). The result depends only on the style sheet and the paragraph's own properties.
- Hashing the cache `Key` of every paragraph (SipHash, `HashSet::insert` into `cache.used`): about 11%.
- Table flow and column measures re-run for every table (`place_table`, about 39%, with its own paragraph resolving inside).
- List labels (`next_label` resolves the paragraph again): about 8%.

## What would make it faster

Remembering the resolved paragraph properties per style and paragraph (invalidated when the style sheet changes) would remove roughly a third of a keystroke. That needs a cache that survives edits to `StyleSheet.styles`, which is a public field today, so it should be done together with the layout's style-environment hash (`styles_env_hash`). Beyond that, a keystroke only changes one paragraph, so the real fix is to keep the pages before the edited paragraph and stop the pass when the pages after it come out unchanged. That is a change to `pass::layout_pass` and the flow, not a small one.

## Documents with large tables

The same measurement on synthetic files made mostly of tables (four-column rows of a few words, `typing_bench`, per keystroke in the middle):

| Document | Pages | Per keystroke |
|---|---|---|
| One table of 3,000 rows | 141 | 90 to 125 ms |
| 40 tables of 100 rows | 197 | 93 to 112 ms |

Per page this is about five times the cost of running text (316 pages of text: 57 ms with the per-pass style memo). The profile differs too: style resolving for table paragraphs is under 2% of all instructions, because the cell paragraphs already go through the memo for everything but the table style's own patch. The cost is in building each paragraph's cache key (about 9%) and in the row-by-row placement of the table (`place_table`, `layout_table_rows`, `finish_table_rows`, with millions of small copies). A style memo for table paragraphs would save 2 to 3 ms of 100, so it was not built. The fix is the same as for text: do not run the pass again over pages the edit cannot change.
