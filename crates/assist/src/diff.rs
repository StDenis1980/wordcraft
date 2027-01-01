//! What a proposal changed, in words the proposal bar can read out.

use std::sync::Arc;

use craft_assist::Change;
use wordcraft_doc::{Block, Document};

/// At most this many separate changes are listed; the rest are counted.
const MAX_LISTED: usize = 50;

fn fill(template: String, values: &[(&str, usize)]) -> String {
    let mut out = template;
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), &value.to_string());
    }
    out
}

fn same(a: &Arc<Block>, b: &Arc<Block>) -> bool {
    Arc::ptr_eq(a, b) || a == b
}

/// The difference between `before` and `after`: which paragraphs and tables of the body changed,
/// were added or removed, and whether anything else (styles, headers, comments, settings) did.
/// `tr` translates the English templates.
pub fn describe_changes(before: &Document, after: &Document, tr: &dyn Fn(&str) -> String) -> Vec<Change> {
    let (a, b) = (&before.body, &after.body);
    let mut prefix = 0;
    while prefix < a.len() && prefix < b.len() && same(&a[prefix], &b[prefix]) {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < a.len() - prefix && suffix < b.len() - prefix && same(&a[a.len() - 1 - suffix], &b[b.len() - 1 - suffix]) {
        suffix += 1;
    }
    let old_mid = a.len() - prefix - suffix;
    let new_mid = b.len() - prefix - suffix;
    let mut changes = Vec::new();
    let at = |i: usize| Some(format!("p:{i}"));
    if old_mid == new_mid {
        let mut hidden = 0;
        for i in prefix..prefix + new_mid {
            if same(&a[i], &b[i]) {
                continue;
            }
            if changes.len() >= MAX_LISTED {
                hidden += 1;
                continue;
            }
            let template = if matches!(*b[i], Block::Table(_)) { "Table {n} changed" } else { "Paragraph {n} changed" };
            changes.push(Change { summary: fill(tr(template), &[("n", i + 1)]), location: at(i) });
        }
        if hidden > 0 {
            changes.push(Change { summary: fill(tr("{n} more changes in the text"), &[("n", hidden)]), location: None });
        }
    } else if old_mid == 0 {
        // Blocks are numbered as in "Paragraph {n} changed"; a table counts as one block.
        let template = match (new_mid, prefix) {
            (1, 0) => "A paragraph or table added at the start",
            (_, 0) => "{n} paragraphs or tables added at the start",
            (1, _) => "A paragraph or table added after paragraph {p}",
            _ => "{n} paragraphs or tables added after paragraph {p}",
        };
        changes.push(Change { summary: fill(tr(template), &[("n", new_mid), ("p", prefix)]), location: at(prefix) });
    } else if new_mid == 0 {
        let template = if old_mid == 1 { "Paragraph or table {p} removed" } else { "Paragraphs or tables {p} to {q} removed" };
        changes.push(Change { summary: fill(tr(template), &[("p", prefix + 1), ("q", prefix + old_mid)]), location: at(prefix.saturating_sub(1)) });
    } else {
        let template = match (old_mid, new_mid) {
            (1, _) => "Paragraph or table {p} replaced by {m} paragraphs or tables",
            (_, 1) => "Paragraphs or tables {p} to {q} replaced by one paragraph or table",
            _ => "Paragraphs or tables {p} to {q} replaced by {m} paragraphs or tables",
        };
        changes.push(Change { summary: fill(tr(template), &[("p", prefix + 1), ("q", prefix + old_mid), ("m", new_mid)]), location: at(prefix) });
    }
    let mut rest_before = before.clone();
    rest_before.body = after.body.clone();
    if &rest_before != after {
        changes.push(Change { summary: tr("Styles, headers, footers, comments or document settings changed"), location: None });
    }
    changes
}
