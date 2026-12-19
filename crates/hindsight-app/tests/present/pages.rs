//! `present::pages`: whole systems cut into pages, and the place kept by measure.

use hindsight_app::present::pages::{Page, Pages, SystemSpan, page_of_measure, paginate};

/// `n` systems of `height` each, `gap` apart, four measures to a system.
fn spans(n: usize, height: f32, gap: f32) -> Vec<SystemSpan> {
    (0..n)
        .map(|i| {
            let top = i as f32 * (height + gap);
            SystemSpan {
                first_measure: i * 4,
                top,
                bottom: top + height,
            }
        })
        .collect()
}

#[test]
fn rule_1_every_system_is_on_exactly_one_page_in_order() {
    let s = spans(10, 100.0, 20.0);
    let pages = paginate(&s, 350.0);
    let mut next = 0;
    for range in &pages.ranges {
        assert!(!range.is_empty());
        assert_eq!(range.start, next, "pages are consecutive");
        next = range.end;
    }
    assert_eq!(next, s.len(), "every system is covered");
}

#[test]
fn rule_2_a_page_takes_systems_while_they_fit_the_height() {
    // 100 high with 20 between: two systems span 220, three span 340.
    let s = spans(7, 100.0, 20.0);
    assert_eq!(paginate(&s, 340.0).ranges, vec![0..3, 3..6, 6..7]);
    assert_eq!(
        paginate(&s, 339.0).ranges,
        vec![0..2, 2..4, 4..6, 6..7],
        "one unit less and the third system no longer fits"
    );
}

#[test]
fn rule_2_the_page_is_measured_from_its_own_first_system() {
    // Uneven systems: the second page starts lower and is measured from there.
    let s = vec![
        SystemSpan {
            first_measure: 0,
            top: 0.0,
            bottom: 100.0,
        },
        SystemSpan {
            first_measure: 4,
            top: 120.0,
            bottom: 300.0,
        },
        SystemSpan {
            first_measure: 8,
            top: 320.0,
            bottom: 400.0,
        },
        SystemSpan {
            first_measure: 12,
            top: 420.0,
            bottom: 500.0,
        },
    ];
    assert_eq!(paginate(&s, 180.0).ranges, vec![0..1, 1..2, 2..4]);
}

#[test]
fn rule_3_a_system_taller_than_the_height_stands_alone() {
    let s = vec![
        SystemSpan {
            first_measure: 0,
            top: 0.0,
            bottom: 90.0,
        },
        SystemSpan {
            first_measure: 4,
            top: 110.0,
            bottom: 900.0,
        },
        SystemSpan {
            first_measure: 8,
            top: 920.0,
            bottom: 1010.0,
        },
    ];
    let pages = paginate(&s, 200.0);
    assert_eq!(pages.ranges, vec![0..1, 1..2, 2..3]);
    assert_eq!(
        paginate(&s, 0.0).ranges,
        vec![0..1, 1..2, 2..3],
        "even no height at all gives each system a page"
    );
}

#[test]
fn rule_4_no_systems_no_pages() {
    let pages = paginate(&[], 500.0);
    assert!(pages.is_empty());
    assert_eq!(pages.len(), 0);
    assert_eq!(pages, Pages::default());
    assert_eq!(page_of_measure(&pages, &[], 7), 0);
}

#[test]
fn rule_5_the_page_of_a_measure_is_the_page_of_its_system() {
    let s = spans(6, 100.0, 20.0);
    let pages = paginate(&s, 220.0);
    assert_eq!(pages.ranges, vec![0..2, 2..4, 4..6]);
    // Measures 0 to 3 are system 0, 4 to 7 system 1, and so on.
    for (measure, page) in [(0, 0), (3, 0), (4, 0), (7, 0), (8, 1), (15, 1), (16, 2)] {
        assert_eq!(
            page_of_measure(&pages, &s, measure),
            page,
            "measure {measure}"
        );
    }
}

#[test]
fn rule_5_an_anchor_inside_a_system_belongs_to_that_system() {
    let s = spans(4, 100.0, 20.0);
    let pages = paginate(&s, 100.0);
    assert_eq!(pages.len(), 4);
    assert_eq!(
        page_of_measure(&pages, &s, 9),
        2,
        "measure 9 is in system 2"
    );
}

#[test]
fn rule_5_an_anchor_before_the_first_system_is_page_zero_and_after_the_last_the_last_page() {
    let mut s = spans(4, 100.0, 20.0);
    for span in &mut s {
        span.first_measure += 10;
    }
    let pages = paginate(&s, 100.0);
    assert_eq!(page_of_measure(&pages, &s, 0), 0);
    assert_eq!(page_of_measure(&pages, &s, 9), 0);
    assert_eq!(page_of_measure(&pages, &s, 10), 0);
    assert_eq!(page_of_measure(&pages, &s, 1000), pages.len() - 1);
}

#[test]
fn rule_6_equal_inputs_give_equal_pages() {
    let s = spans(25, 87.5, 13.25);
    assert_eq!(paginate(&s, 400.0), paginate(&s.clone(), 400.0));
}

#[test]
fn a_smaller_height_never_gives_fewer_pages() {
    let s = spans(30, 100.0, 20.0);
    let mut before = 0;
    for height in (50..=3_000).rev().step_by(25) {
        let count = paginate(&s, height as f32).len();
        assert!(
            count >= before,
            "height {height} gave {count} after {before}"
        );
        before = count;
    }
}

#[test]
fn the_page_text_counts_from_one() {
    let first = Page { index: 0, of: 12 };
    assert_eq!(first.text(), "Page 1 of 12");
    let last = Page { index: 11, of: 12 };
    assert_eq!(last.text(), "Page 12 of 12");
    assert_eq!(Page { index: 0, of: 1 }.text(), "Page 1 of 1");
}
