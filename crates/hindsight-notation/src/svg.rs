//! SVG export of a layout and its marks, with fixed number formatting so output is deterministic.

use crate::geom::{PathCmd, Point};
use crate::{Align, Glyph, Item, Layout, MarkLayer, Role, SvgOptions};
use std::fmt::Write;

const BACKGROUND: &str = "#ffffff";
const FRAME_COLOUR: &str = "#b0b0b0";

/// Fixed palette, ink first.
fn colour(role: Role, greyscale: bool) -> &'static str {
    // The greys are spaced so that roles stay apart in the greyscale review.
    match (role, greyscale) {
        (Role::Ink, false) => "#000000",
        (Role::Sharp, false) => "#d9480f",
        (Role::Flat, false) => "#1c6dd0",
        (Role::Early, false) => "#7b2fbe",
        (Role::Late, false) => "#0b8a80",
        (Role::Attention, false) => "#c2185b",
        (Role::Ink, true) => "#000000",
        (Role::Attention, true) => "#2b2b2b",
        (Role::Sharp, true) => "#515151",
        (Role::Early, true) => "#777777",
        (Role::Flat, true) => "#9a9a9a",
        (Role::Late, true) => "#b8b8b8",
    }
}

/// Two decimals; `-0.00` and non-finite values become `0.00`, so output never depends on a
/// sign of zero.
fn num(v: f32) -> String {
    let s = if v.is_finite() {
        format!("{v:.2}")
    } else {
        "0.00".to_string()
    };
    if s == "-0.00" { "0.00".to_string() } else { s }
}

/// Appends `p` as "x y".
fn pt(out: &mut String, p: Point) {
    let _ = write!(out, "{} {}", num(p.x), num(p.y));
}

/// The `d` attribute for `path`.
fn path_data(path: &[PathCmd]) -> String {
    let mut d = String::new();
    for (i, cmd) in path.iter().enumerate() {
        if i > 0 {
            d.push(' ');
        }
        match *cmd {
            PathCmd::MoveTo(p) => {
                d.push_str("M ");
                pt(&mut d, p);
            }
            PathCmd::LineTo(p) => {
                d.push_str("L ");
                pt(&mut d, p);
            }
            PathCmd::CubicTo(a, b, c) => {
                d.push_str("C ");
                pt(&mut d, a);
                d.push(' ');
                pt(&mut d, b);
                d.push(' ');
                pt(&mut d, c);
            }
            PathCmd::Close => d.push('Z'),
        }
    }
    d
}

/// `text` escaped for use as XML text or as an attribute value.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// The id under which a glyph's outline is defined once and referenced by `<use>`.
fn glyph_id(glyph: Glyph) -> String {
    format!("g-{}", glyph.smufl_name())
}

/// Every item of the layout and the marks, in drawing order.
fn all_items<'a>(
    layout: &'a Layout,
    marks: Option<&'a MarkLayer>,
) -> impl Iterator<Item = &'a Item> {
    layout.systems.iter().enumerate().flat_map(move |(i, s)| {
        let m = marks.and_then(|m| m.systems.get(i)).into_iter().flatten();
        s.items.iter().chain(m)
    })
}

/// Appends the SVG element for one item.
fn write_item(out: &mut String, item: &Item, options: &SvgOptions) {
    let grey = options.greyscale;
    match item {
        Item::Glyph {
            glyph,
            origin,
            staff_space,
            role,
        } => {
            let _ = writeln!(
                out,
                "<use href=\"#{}\" transform=\"translate({} {}) scale({})\" fill=\"{}\"/>",
                glyph_id(*glyph),
                num(origin.x),
                num(origin.y),
                num(*staff_space),
                colour(*role, grey)
            );
        }
        Item::Line {
            from,
            to,
            thickness,
            dash,
            role,
        } => {
            let _ = write!(
                out,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"",
                num(from.x),
                num(from.y),
                num(to.x),
                num(to.y),
                colour(*role, grey),
                num(*thickness)
            );
            if let Some(d) = dash {
                let _ = write!(out, " stroke-dasharray=\"{0} {0}\"", num(*d));
            }
            out.push_str("/>\n");
        }
        Item::Fill { path, role } => {
            let _ = writeln!(
                out,
                "<path d=\"{}\" fill=\"{}\"/>",
                path_data(path),
                colour(*role, grey)
            );
        }
        Item::Stroke {
            path,
            thickness,
            dash,
            role,
        } => {
            let _ = write!(
                out,
                "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"",
                path_data(path),
                colour(*role, grey),
                num(*thickness)
            );
            if let Some(d) = dash {
                let _ = write!(out, " stroke-dasharray=\"{0} {0}\"", num(*d));
            }
            out.push_str("/>\n");
        }
        Item::Text {
            text,
            frame,
            size,
            align,
            role,
        } => {
            let (x, anchor) = match align {
                Align::Start => (frame.x, "start"),
                Align::Center => (frame.x + frame.width / 2.0, "middle"),
                Align::End => (frame.x + frame.width, "end"),
            };
            let _ = writeln!(
                out,
                "<text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"{}\" text-anchor=\"{}\" dominant-baseline=\"central\" fill=\"{}\">{}</text>",
                num(x),
                num(frame.y + frame.height / 2.0),
                num(*size),
                anchor,
                colour(*role, grey),
                escape(text)
            );
            if options.show_text_frames {
                let _ = writeln!(
                    out,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.50\" stroke-dasharray=\"2.00 2.00\"/>",
                    num(frame.x),
                    num(frame.y),
                    num(frame.width),
                    num(frame.height),
                    FRAME_COLOUR
                );
            }
        }
    }
}

/// A self-contained SVG document, byte-identical for identical input. For tests and review.
pub fn svg(layout: &Layout, marks: Option<&MarkLayer>, options: &SvgOptions) -> String {
    let mut out = String::new();
    let (w, h) = (num(layout.width), num(layout.height));
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
    );

    // Linear scan over a handful of glyphs: no hashing, so the order is the first-use order.
    let mut used: Vec<Glyph> = Vec::new();
    for item in all_items(layout, marks) {
        if let Item::Glyph { glyph, .. } = item
            && !used.contains(glyph)
        {
            used.push(*glyph);
        }
    }
    if !used.is_empty() {
        out.push_str("<defs>\n");
        for g in &used {
            let _ = writeln!(
                out,
                "<path id=\"{}\" d=\"{}\"/>",
                glyph_id(*g),
                path_data(g.outline())
            );
        }
        out.push_str("</defs>\n");
    }

    let _ = writeln!(
        out,
        "<rect x=\"0.00\" y=\"0.00\" width=\"{w}\" height=\"{h}\" fill=\"{BACKGROUND}\"/>"
    );

    for (i, system) in layout.systems.iter().enumerate() {
        let _ = writeln!(out, "<g id=\"system-{i}\">");
        for item in &system.items {
            write_item(&mut out, item, options);
        }
        out.push_str("</g>\n");
        if let Some(m) = marks {
            let _ = writeln!(out, "<g id=\"marks-{i}\">");
            for item in m.systems.get(i).into_iter().flatten() {
                write_item(&mut out, item, options);
            }
            out.push_str("</g>\n");
        }
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::System;
    use crate::geom::Rect;
    use crate::layout::Private;
    use std::collections::HashMap;

    /// A layout holding the given systems' items (tests only).
    pub(crate) fn layout_of(width: f32, height: f32, systems: Vec<Vec<Item>>) -> Layout {
        let systems: Vec<System> = systems
            .into_iter()
            .map(|items| System {
                measures: 0..1,
                bounds: Rect {
                    x: 0.0,
                    y: 0.0,
                    width,
                    height,
                },
                staff_top: 0.0,
                #[cfg(feature = "test-hooks")]
                tags: vec![crate::ItemTag::new(crate::TagKind::Marking); items.len()],
                items,
                notes: Vec::new(),
            })
            .collect();
        Layout {
            systems,
            width,
            height,
            staff_space: 8.0,
            reserve_mark_room: false,
            private: Private {
                index: HashMap::new(),
                systems: Vec::new(),
            },
        }
    }

    /// A point.
    fn p(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    /// One item of each kind.
    fn sample_items() -> Vec<Item> {
        vec![
            Item::Glyph {
                glyph: Glyph::NoteheadBlack,
                origin: p(10.0, 20.0),
                staff_space: 8.0,
                role: Role::Ink,
            },
            Item::Line {
                from: p(0.0, 5.0),
                to: p(50.0, 5.0),
                thickness: 1.0,
                dash: Some(3.0),
                role: Role::Ink,
            },
            Item::Fill {
                path: vec![
                    PathCmd::MoveTo(p(1.0, 1.0)),
                    PathCmd::LineTo(p(4.0, 1.0)),
                    PathCmd::CubicTo(p(5.0, 2.0), p(5.0, 3.0), p(4.0, 4.0)),
                    PathCmd::Close,
                ],
                role: Role::Sharp,
            },
            Item::Stroke {
                path: vec![PathCmd::MoveTo(p(0.0, 0.0)), PathCmd::LineTo(p(2.0, -0.0))],
                thickness: 0.5,
                dash: None,
                role: Role::Late,
            },
            Item::Text {
                text: "a<b".to_string(),
                frame: Rect {
                    x: 10.0,
                    y: 30.0,
                    width: 20.0,
                    height: 10.0,
                },
                size: 9.0,
                align: Align::Center,
                role: Role::Ink,
            },
        ]
    }

    #[test]
    fn one_item_of_each_kind() {
        let layout = layout_of(100.0, 50.0, vec![sample_items()]);
        let got = svg(&layout, None, &SvgOptions::default());
        let notehead = path_data(Glyph::NoteheadBlack.outline());
        let expected = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100.00\" height=\"50.00\" viewBox=\"0 0 100.00 50.00\">\n\
<defs>\n\
<path id=\"g-noteheadBlack\" d=\"{notehead}\"/>\n\
</defs>\n\
<rect x=\"0.00\" y=\"0.00\" width=\"100.00\" height=\"50.00\" fill=\"#ffffff\"/>\n\
<g id=\"system-0\">\n\
<use href=\"#g-noteheadBlack\" transform=\"translate(10.00 20.00) scale(8.00)\" fill=\"#000000\"/>\n\
<line x1=\"0.00\" y1=\"5.00\" x2=\"50.00\" y2=\"5.00\" stroke=\"#000000\" stroke-width=\"1.00\" stroke-dasharray=\"3.00 3.00\"/>\n\
<path d=\"M 1.00 1.00 L 4.00 1.00 C 5.00 2.00 5.00 3.00 4.00 4.00 Z\" fill=\"#d9480f\"/>\n\
<path d=\"M 0.00 0.00 L 2.00 0.00\" fill=\"none\" stroke=\"#0b8a80\" stroke-width=\"0.50\"/>\n\
<text x=\"20.00\" y=\"35.00\" font-family=\"sans-serif\" font-size=\"9.00\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"#000000\">a&lt;b</text>\n\
</g>\n\
</svg>\n"
        );
        assert_eq!(got, expected);
        assert!(notehead.starts_with("M 0.39 0.50 C 0.74 0.50"));
    }

    #[test]
    fn negative_zero_prints_as_zero() {
        assert_eq!(num(-0.0), "0.00");
        assert_eq!(num(-0.004), "0.00");
        assert_eq!(num(0.006), "0.01");
        assert_eq!(num(-1.256), "-1.26");
        assert_eq!(num(f32::NAN), "0.00");
        let layout = layout_of(
            10.0,
            10.0,
            vec![vec![Item::Line {
                from: p(-0.0, -0.001),
                to: p(1.0, 1.0),
                thickness: 1.0,
                dash: None,
                role: Role::Ink,
            }]],
        );
        let s = svg(&layout, None, &SvgOptions::default());
        assert!(!s.contains("-0.00"));
        assert!(s.contains("x1=\"0.00\" y1=\"0.00\""));
    }

    #[test]
    fn greyscale_differs_and_uses_no_colour() {
        let items: Vec<Item> = [
            Role::Ink,
            Role::Sharp,
            Role::Flat,
            Role::Early,
            Role::Late,
            Role::Attention,
        ]
        .into_iter()
        .map(|role| Item::Fill {
            path: vec![PathCmd::MoveTo(p(0.0, 0.0)), PathCmd::LineTo(p(1.0, 1.0))],
            role,
        })
        .collect();
        let layout = layout_of(10.0, 10.0, vec![items]);
        let col = svg(&layout, None, &SvgOptions::default());
        let grey = svg(
            &layout,
            None,
            &SvgOptions {
                greyscale: true,
                show_text_frames: false,
            },
        );
        assert_ne!(col, grey);
        for role in [
            Role::Ink,
            Role::Sharp,
            Role::Flat,
            Role::Early,
            Role::Late,
            Role::Attention,
        ] {
            let g = colour(role, true);
            let (r, gg, b) = (&g[1..3], &g[3..5], &g[5..7]);
            assert!(r == gg && gg == b, "{g} is not grey");
        }
        let mut greys: Vec<&str> = [
            Role::Ink,
            Role::Sharp,
            Role::Flat,
            Role::Early,
            Role::Late,
            Role::Attention,
        ]
        .iter()
        .map(|r| colour(*r, true))
        .collect();
        greys.sort_unstable();
        greys.dedup();
        assert_eq!(greys.len(), 6);
        for g in &greys {
            assert!(grey.contains(g));
        }
    }

    #[test]
    fn text_frames_add_rectangles() {
        let layout = layout_of(100.0, 50.0, vec![sample_items()]);
        let plain = svg(&layout, None, &SvgOptions::default());
        let framed = svg(
            &layout,
            None,
            &SvgOptions {
                greyscale: false,
                show_text_frames: true,
            },
        );
        // The background rectangle is the only one without frames.
        assert_eq!(plain.matches("<rect").count(), 1);
        assert_eq!(framed.matches("<rect").count(), 2);
        assert!(framed.contains(
            "<rect x=\"10.00\" y=\"30.00\" width=\"20.00\" height=\"10.00\" fill=\"none\" stroke=\"#b0b0b0\""
        ));
    }

    #[test]
    fn text_alignment() {
        let frame = Rect {
            x: 10.0,
            y: 0.0,
            width: 20.0,
            height: 8.0,
        };
        let text = |align| Item::Text {
            text: "x".into(),
            frame,
            size: 6.0,
            align,
            role: Role::Ink,
        };
        let layout = layout_of(
            50.0,
            10.0,
            vec![vec![
                text(Align::Start),
                text(Align::Center),
                text(Align::End),
            ]],
        );
        let s = svg(&layout, None, &SvgOptions::default());
        assert!(s.contains("<text x=\"10.00\" y=\"4.00\""));
        assert!(s.contains("text-anchor=\"start\""));
        assert!(s.contains("<text x=\"20.00\" y=\"4.00\""));
        assert!(s.contains("<text x=\"30.00\" y=\"4.00\""));
        assert!(s.contains("text-anchor=\"end\""));
    }

    #[test]
    fn glyph_defs_in_first_use_order_once_marks_after_system() {
        let glyph = |g, x| Item::Glyph {
            glyph: g,
            origin: p(x, 0.0),
            staff_space: 8.0,
            role: Role::Ink,
        };
        let layout = layout_of(
            100.0,
            50.0,
            vec![
                vec![
                    glyph(Glyph::NoteheadHalf, 1.0),
                    glyph(Glyph::NoteheadBlack, 2.0),
                    glyph(Glyph::NoteheadHalf, 3.0),
                ],
                vec![glyph(Glyph::GClef, 4.0)],
            ],
        );
        let marks = MarkLayer {
            systems: vec![
                vec![glyph(Glyph::FClef, 5.0)],
                vec![Item::Fill {
                    path: vec![PathCmd::MoveTo(p(0.0, 0.0)), PathCmd::LineTo(p(1.0, 1.0))],
                    role: Role::Flat,
                }],
            ],
            skipped: 0,
            superseded: 0,
            overflowed: 0,
            #[cfg(feature = "test-hooks")]
            tags: vec![Vec::new(), Vec::new()],
        };
        let s = svg(&layout, Some(&marks), &SvgOptions::default());
        let ids: Vec<usize> = ["g-noteheadHalf\"", "g-noteheadBlack\"", "g-fClef\""]
            .iter()
            .map(|id| s.find(&format!("id=\"{id}")).unwrap())
            .collect();
        assert!(ids[0] < ids[1]);
        assert_eq!(s.matches("id=\"g-noteheadHalf\"").count(), 1);
        // Scan order: system 0 items, system 0 marks, system 1 items.
        let (gclef, fclef) = (
            s.find("id=\"g-gClef\"").unwrap(),
            s.find("id=\"g-fClef\"").unwrap(),
        );
        assert!(fclef < gclef);
        let (sys0, marks0, sys1, marks1) = (
            s.find("id=\"system-0\"").unwrap(),
            s.find("id=\"marks-0\"").unwrap(),
            s.find("id=\"system-1\"").unwrap(),
            s.find("id=\"marks-1\"").unwrap(),
        );
        assert!(sys0 < marks0 && marks0 < sys1 && sys1 < marks1);
        assert!(!svg(&layout, None, &SvgOptions::default()).contains("marks-0"));
    }

    #[test]
    fn two_calls_are_identical() {
        let layout = layout_of(100.0, 50.0, vec![sample_items()]);
        let o = SvgOptions {
            greyscale: true,
            show_text_frames: true,
        };
        assert_eq!(svg(&layout, None, &o), svg(&layout, None, &o));
    }
}
