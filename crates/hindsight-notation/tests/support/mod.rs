//! Shared test support: fixtures through the engine, goldens, standard requests, geometry
//! helpers and mark sets.
//!
//! Each test binary uses a different subset, so unused items are expected.
#![allow(dead_code)]

use hindsight_core::{
    DeclaredProvenance, Engine, EngineConfig, ImportScore, Include, Notation, Rational, Score,
    ScoreNote,
};
use hindsight_notation::{
    AboveShape, BelowShape, DEFAULT_STAFF_SPACE, HeadShape, Item, JumpEnd, Layout, LayoutRequest,
    Mark, PathCmd, Point, Rect, Role, System, Tier, layout,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// ---- fixtures -----------------------------------------------------------------------------

/// A fresh engine with a private work directory and the default configuration.
pub fn test_engine() -> Engine {
    Engine::new(EngineConfig::default()).expect("engine")
}

/// The directory of this crate's focused fixtures.
pub fn focused_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("scores")
}

/// The directory of the engine's own fixtures.
pub fn engine_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hindsight-core")
        .join("tests")
        .join("fixtures")
        .join("scores")
}

/// The directory of the goldens.
pub fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
}

/// The directory of this crate's sources.
pub fn src_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// One score file the tests lay out.
#[derive(Clone, Debug)]
pub struct FixtureFile {
    /// The fixture's name: the file stem, with `core-` in front for an engine fixture whose stem
    /// a focused fixture already has (`double_stops`). Golden names start with it.
    pub name: String,
    /// Absolute path.
    pub path: PathBuf,
    /// The part the engine tests use for multi-part files.
    pub part_id: Option<String>,
}

/// Score files of a directory with the extensions the engine reads, sorted by file name.
fn score_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|e| e.expect("dir entry").path())
        .filter(|p| p.is_file())
        .filter(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("musicxml" | "xml" | "mxl")
            )
        })
        .collect();
    files.sort();
    files
}

/// The file name of `path` without its extension.
fn stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .expect("file stem")
        .to_string()
}

/// Every candidate file: the focused fixtures, then the engine's own. Engine files the engine
/// rejects are dropped later, by `all_fixtures`.
pub fn fixture_files() -> Vec<FixtureFile> {
    let mut out: Vec<FixtureFile> = score_files(&focused_dir())
        .into_iter()
        .map(|path| FixtureFile {
            name: stem(&path),
            path,
            part_id: None,
        })
        .collect();
    let focused: Vec<String> = out.iter().map(|f| f.name.clone()).collect();
    for path in score_files(&engine_dir()) {
        let s = stem(&path);
        let name = if focused.contains(&s) {
            format!("core-{s}")
        } else {
            s.clone()
        };
        // The engine picks the cello part of a multi-part file itself, except when the parts are
        // ambiguous: then the part is named, as the engine's own tests name it.
        let part_id = (s == "ambiguous_parts").then(|| "P2".to_string());
        out.push(FixtureFile {
            name,
            path,
            part_id,
        });
    }
    out
}

/// An imported fixture: what the renderer needs and what the tests compare it with.
#[derive(Debug)]
pub struct Loaded {
    pub name: String,
    pub notation: Notation,
    pub score: Score,
    /// The score's note ids in the engine's order.
    pub note_ids: Vec<String>,
}

impl Loaded {
    /// The engine's notes.
    pub fn notes(&self) -> &[ScoreNote] {
        self.score.notes.as_deref().expect("score has notes")
    }

    /// Lays the notation out.
    pub fn layout(&self, request: &LayoutRequest) -> Layout {
        layout(&self.notation, request)
    }

    /// The unique note id at (measure, voice, offset as n/d, written name such as `C#4`,
    /// grace or not).
    ///
    /// # Panics
    ///
    /// When there is no such note or more than one.
    pub fn id_of(
        &self,
        measure: usize,
        voice: &str,
        offset: (i64, i64),
        name: &str,
        grace: bool,
    ) -> String {
        let found: Vec<&ScoreNote> = self
            .notes()
            .iter()
            .filter(|n| {
                n.measure_index == measure
                    && n.voice == voice
                    && n.offset == Rational::new(offset.0, offset.1)
                    && n.pitch.name == name
                    && (n.kind == hindsight_core::NoteKind::Grace) == grace
            })
            .collect();
        assert_eq!(
            found.len(),
            1,
            "{}: expected one note at m{measure} v{voice} {}/{} {name} grace={grace}, found {}",
            self.name,
            offset.0,
            offset.1,
            found.len()
        );
        found[0].id.clone()
    }
}

/// Import one score as hand-authored, without sidecar detection, and read everything the tests
/// need. The engine (and its work directory) is dropped before returning.
fn import(file: &FixtureFile) -> Result<Loaded, String> {
    let engine = test_engine();
    let mut req = ImportScore::new(file.path.clone());
    req.detect_sidecar = false;
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    req.part_id = file.part_id.clone();
    let summary = engine.import_score(req).map_err(|e| e.to_string())?;
    let score = engine
        .score(&summary.id, Include::ALL)
        .map_err(|e| e.to_string())?;
    let notation = engine.notation(&summary.id).map_err(|e| e.to_string())?;
    let note_ids = score
        .notes
        .as_ref()
        .map(|ns| ns.iter().map(|n| n.id.clone()).collect())
        .unwrap_or_default();
    Ok(Loaded {
        name: file.name.clone(),
        notation,
        score,
        note_ids,
    })
}

static CACHE: Mutex<BTreeMap<String, Result<Arc<Loaded>, String>>> = Mutex::new(BTreeMap::new());

/// Imports the fixture called `name`, once per process.
fn load(name: &str) -> Result<Arc<Loaded>, String> {
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(hit) = cache.get(name) {
        return hit.clone();
    }
    let file = fixture_files()
        .into_iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("no fixture called {name}"))?;
    let result = import(&file).map(Arc::new);
    cache.insert(name.to_string(), result.clone());
    result
}

/// The notation and note ids of a fixture, by name.
///
/// # Panics
///
/// When the file is missing or the engine rejects it.
pub fn notation_of(name: &str) -> Arc<Loaded> {
    load(name).unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

/// Names of every fixture the engine imports: all focused fixtures and every engine fixture it
/// accepts (the others are skipped), focused first.
pub fn all_fixtures() -> Vec<String> {
    fixture_files()
        .into_iter()
        .filter(|f| load(&f.name).is_ok())
        .map(|f| f.name)
        .collect()
}

/// Only the focused fixtures of this crate.
pub fn focused_fixtures() -> Vec<String> {
    score_files(&focused_dir())
        .iter()
        .map(|p| stem(p))
        .collect()
}

// ---- requests -----------------------------------------------------------------------------

/// The two widths of the goldens and properties.
pub const WIDTHS: [f32; 2] = [360.0, 1000.0];

/// A request at the default staff space.
pub fn request(width: f32, reserve_mark_room: bool) -> LayoutRequest {
    LayoutRequest {
        width,
        staff_space: DEFAULT_STAFF_SPACE,
        reserve_mark_room,
    }
}

/// 360 and 1000 px, each without and with reserved room.
pub fn standard_requests() -> Vec<LayoutRequest> {
    let mut v = Vec::new();
    for room in [false, true] {
        for w in WIDTHS {
            v.push(request(w, room));
        }
    }
    v
}

/// 360 and 1000 px without reserved room.
pub fn plain_requests() -> Vec<LayoutRequest> {
    WIDTHS.iter().map(|&w| request(w, false)).collect()
}

// ---- goldens ------------------------------------------------------------------------------

/// Compares `svg` with the golden called `name` byte for byte; with `HINDSIGHT_BLESS=1` it
/// rewrites the golden instead. A missing golden is an error.
pub fn check_golden(name: &str, svg: &str) -> Result<(), String> {
    let path = golden_dir().join(format!("{name}.svg"));
    if std::env::var("HINDSIGHT_BLESS").as_deref() == Ok("1") {
        let same = std::fs::read_to_string(&path).is_ok_and(|old| old == svg);
        if !same {
            std::fs::create_dir_all(golden_dir()).map_err(|e| format!("{name}: mkdir: {e}"))?;
            std::fs::write(&path, svg).map_err(|e| format!("{name}: write: {e}"))?;
        }
        return Ok(());
    }
    let expected = std::fs::read(&path).map_err(|_| {
        format!(
            "{name}: golden {} is missing; review the SVG, then bless it with \
             HINDSIGHT_BLESS=1 cargo test -p hindsight-notation",
            path.display()
        )
    })?;
    if expected == svg.as_bytes() {
        return Ok(());
    }
    let expected = String::from_utf8_lossy(&expected);
    let line = expected
        .lines()
        .zip(svg.lines())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| expected.lines().count().min(svg.lines().count()));
    Err(format!(
        "{name}: differs from {} (first difference on line {}: expected {:?}, got {:?}); \
         if the change is intended, review it and re-bless with HINDSIGHT_BLESS=1",
        path.display(),
        line + 1,
        expected.lines().nth(line).unwrap_or("<end>"),
        svg.lines().nth(line).unwrap_or("<end>")
    ))
}

/// [`check_golden`], panicking on a difference.
pub fn assert_golden(name: &str, svg: &str) {
    if let Err(e) = check_golden(name, svg) {
        panic!("{e}");
    }
}

/// Panics listing every failure of a batch of golden checks.
pub fn assert_all_ok(what: &str, results: Vec<Result<(), String>>) {
    let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
    assert!(
        failures.is_empty(),
        "{what}: {} failure(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---- geometry -----------------------------------------------------------------------------

/// Corner and control points of a path, in order.
pub fn path_points(path: &[PathCmd]) -> Vec<Point> {
    let mut pts = Vec::new();
    for c in path {
        match *c {
            PathCmd::MoveTo(p) | PathCmd::LineTo(p) => pts.push(p),
            PathCmd::CubicTo(a, b, c) => pts.extend([a, b, c]),
            PathCmd::Close => {}
        }
    }
    pts
}

/// The box of a set of points.
pub fn points_bounds(pts: &[Point]) -> Option<Rect> {
    let first = pts.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Some(Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// The drawn extent of an item in layout px: glyph bounds scaled and placed, lines and strokes
/// widened by half their thickness, text as its frame.
pub fn item_bounds(item: &Item) -> Option<Rect> {
    match item {
        Item::Glyph {
            glyph,
            origin,
            staff_space,
            ..
        } => {
            let b = glyph.bounds();
            Some(Rect {
                x: origin.x + b.x * staff_space,
                y: origin.y + b.y * staff_space,
                width: b.width * staff_space,
                height: b.height * staff_space,
            })
        }
        Item::Line {
            from,
            to,
            thickness,
            ..
        } => {
            let b = points_bounds(&[*from, *to])?;
            Some(grow(&b, thickness / 2.0))
        }
        Item::Fill { path, .. } => points_bounds(&path_points(path)),
        Item::Stroke {
            path, thickness, ..
        } => points_bounds(&path_points(path)).map(|b| grow(&b, thickness / 2.0)),
        Item::Text { frame, .. } => Some(*frame),
    }
}

/// `r` grown by `d` on every side.
pub fn grow(r: &Rect, d: f32) -> Rect {
    Rect {
        x: r.x - d,
        y: r.y - d,
        width: r.width + 2.0 * d,
        height: r.height + 2.0 * d,
    }
}

/// The box around several items.
pub fn items_bounds(items: &[Item]) -> Rect {
    let rects: Vec<Rect> = items.iter().filter_map(item_bounds).collect();
    let mut it = rects.into_iter();
    let first = it.next().expect("at least one item with an extent");
    it.fold(first, |acc, r| acc.union(&r))
}

/// The right edge of `r`.
pub fn right(r: &Rect) -> f32 {
    r.x + r.width
}

/// The bottom edge of `r`.
pub fn bottom(r: &Rect) -> f32 {
    r.y + r.height
}

/// The centre of `r`.
pub fn center(r: &Rect) -> Point {
    Point {
        x: r.x + r.width / 2.0,
        y: r.y + r.height / 2.0,
    }
}

/// Whether the interiors share more than `eps` in both directions.
pub fn rects_overlap(a: &Rect, b: &Rect, eps: f32) -> bool {
    a.x + eps < right(b) && b.x + eps < right(a) && a.y + eps < bottom(b) && b.y + eps < bottom(a)
}

/// Whether `inner` lies inside `outer`, with a tolerance.
pub fn rect_contains_rect(outer: &Rect, inner: &Rect, eps: f32) -> bool {
    outer.x <= inner.x + eps
        && outer.y <= inner.y + eps
        && right(outer) + eps >= right(inner)
        && bottom(outer) + eps >= bottom(inner)
}

/// A system's items with their tags (the two lists are parallel).
pub fn tagged(sys: &System) -> impl Iterator<Item = (&Item, &hindsight_notation::ItemTag)> {
    assert_eq!(sys.items.len(), sys.tags.len(), "one tag per item");
    sys.items.iter().zip(sys.tags.iter())
}

/// Ids of the layout's entries in reading order.
pub fn entry_ids(layout: &Layout) -> Vec<String> {
    layout.notes().map(|n| n.note_id.clone()).collect()
}

/// A label for failure messages.
pub fn describe(name: &str, req: &LayoutRequest) -> String {
    format!(
        "{name} at {} px{}",
        req.width,
        if req.reserve_mark_room {
            " with room"
        } else {
            ""
        }
    )
}

// ---- mark sets ----------------------------------------------------------------------------

const ROLES: [Role; 5] = [
    Role::Sharp,
    Role::Flat,
    Role::Early,
    Role::Late,
    Role::Attention,
];

/// The role of the k-th mark, cycling through every coloured role.
pub fn role_cycle(k: usize) -> Role {
    ROLES[k % ROLES.len()]
}

/// On every note of the layout (reading order): an above mark (triangle up and down in turn) at
/// `tier`, a below mark (chevron left and right in turn) at `tier`, and a head mark (ring and
/// dashed ring in turn); a "+" after every fourth note; and, with `jumps`, two jumps per system,
/// one back to the first measure and one forward to the last.
pub fn marks_every_kind(layout: &Layout, tier: Tier, jumps: bool) -> Vec<Mark> {
    let mut marks = Vec::new();
    for (k, e) in layout.notes().enumerate() {
        let id = e.note_id.clone();
        marks.push(Mark::Above {
            note_id: id.clone(),
            shape: if k % 2 == 0 {
                AboveShape::TriangleUp
            } else {
                AboveShape::TriangleDown
            },
            tier,
            role: role_cycle(k),
        });
        marks.push(Mark::Below {
            note_id: id.clone(),
            shape: if k % 2 == 0 {
                BelowShape::ChevronLeft
            } else {
                BelowShape::ChevronRight
            },
            tier,
            role: role_cycle(k + 1),
        });
        marks.push(Mark::Head {
            note_id: id.clone(),
            shape: if k % 2 == 0 {
                HeadShape::Ring
            } else {
                HeadShape::DashedRing
            },
            role: role_cycle(k + 2),
        });
        if k % 4 == 3 {
            marks.push(Mark::After {
                note_id: Some(id),
                role: role_cycle(k + 3),
            });
        }
    }
    if jumps {
        let last = layout
            .systems
            .last()
            .map_or(0, |s| s.measures.end)
            .saturating_sub(1);
        for sys in &layout.systems {
            marks.push(Mark::Jump {
                from: JumpEnd::Measure(sys.measures.start),
                to: JumpEnd::Measure(0),
                label: "da capo".into(),
                role: Role::Attention,
            });
            marks.push(Mark::Jump {
                from: JumpEnd::Measure(sys.measures.end - 1),
                to: JumpEnd::Measure(last),
                label: "al fine".into(),
                role: Role::Late,
            });
        }
    }
    marks
}

/// One mark per note, the kinds in turn (above, below, head, "+"), all tiers in turn.
pub fn marks_one_per_note(note_ids: &[String]) -> Vec<Mark> {
    note_ids
        .iter()
        .enumerate()
        .map(|(k, id)| {
            let tier = Tier::new((k % 4) as u8 + 1).expect("tier");
            match k % 4 {
                0 => Mark::Above {
                    note_id: id.clone(),
                    shape: AboveShape::TriangleUp,
                    tier,
                    role: role_cycle(k),
                },
                1 => Mark::Below {
                    note_id: id.clone(),
                    shape: BelowShape::ChevronRight,
                    tier,
                    role: role_cycle(k),
                },
                2 => Mark::Head {
                    note_id: id.clone(),
                    shape: HeadShape::DashedRing,
                    role: role_cycle(k),
                },
                _ => Mark::After {
                    note_id: Some(id.clone()),
                    role: role_cycle(k),
                },
            }
        })
        .collect()
}

/// A tier, from a number that is known to be valid.
pub fn tier(n: u8) -> Tier {
    Tier::new(n).expect("tier 1 to 4")
}
