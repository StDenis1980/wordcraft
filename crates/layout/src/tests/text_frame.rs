//! A frame anchored to its text (`w:framePr` with `w:vAnchor="text"`) floats from its paragraph's
//! place and the body text after it goes around it, as for a page-anchored one.

use super::lay;
use crate::hit;
use wordcraft_doc::props::TextFrame;
use wordcraft_doc::{Document, Path, StoryRef};

fn framed(wrap: &str) -> Document {
    let words = "Alpha ".repeat(120);
    let mut d = Document::from_text(&format!("Side note\n{words}"));
    super::in_wrap_test_font(&mut d);
    d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().props.frame = Some(TextFrame {
        w: Some(150.0),
        x_align: Some("right".into()),
        y: 0.05,
        h_anchor: "margin".into(),
        v_anchor: "text".into(),
        wrap: wrap.into(),
        ..Default::default()
    });
    d
}

#[test]
fn text_goes_around_a_frame_anchored_to_its_text() {
    let l = lay(&framed("around"));
    let lines = hit::page_lines(&l.pages[0], StoryRef::Body);
    let note = lines.iter().find(|h| h.path == &Path::top(0)).expect("the frame's text is laid out");
    let first = lines.iter().find(|h| h.path == &Path::top(1) && h.li == 0).unwrap();
    let below = lines.iter().filter(|h| h.path == &Path::top(1)).skip(8).map(|h| h.right).fold(0.0f32, f32::max);
    assert!(first.top < note.bottom, "the frame floats beside the text, not above it");
    assert!(first.right <= note.left, "the first line ends before the frame");
    assert!(below > note.left, "text below the frame uses the full width again");
}

#[test]
fn a_frame_that_does_not_wrap_leaves_the_text_its_width() {
    let l = lay(&framed("none"));
    let lines = hit::page_lines(&l.pages[0], StoryRef::Body);
    let note = lines.iter().find(|h| h.path == &Path::top(0)).unwrap();
    let first = lines.iter().find(|h| h.path == &Path::top(1) && h.li == 0).unwrap();
    assert!(first.right > note.left, "the text runs under a frame with no wrapping");
}

#[test]
fn paragraphs_in_a_row_with_one_frame_are_stacked_not_overlaid() {
    // Word takes consecutive paragraphs with the same `framePr` for one frame.
    let mut d = Document::from_text(&format!("Side note one\nSide note two\n{}", "Alpha ".repeat(120)));
    super::in_wrap_test_font(&mut d);
    let frame = Some(TextFrame {
        w: Some(150.0),
        x_align: Some("right".into()),
        y: 0.05,
        h_anchor: "margin".into(),
        v_anchor: "text".into(),
        wrap: "around".into(),
        ..Default::default()
    });
    for i in 0..2 {
        d.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props.frame = frame.clone();
    }
    let l = lay(&d);
    let lines = hit::page_lines(&l.pages[0], StoryRef::Body);
    let first = lines.iter().filter(|h| h.path == &Path::top(0)).next_back().unwrap();
    let second = lines.iter().find(|h| h.path == &Path::top(1)).unwrap();
    assert!(second.top >= first.bottom - 0.5, "the second paragraph of the frame starts below the first ({} vs {})", second.top, first.bottom);
    assert!((second.left - first.left).abs() < 0.5, "both are at the frame's left edge");
}
