"""Writes the focused MusicXML fixtures of the notation renderer in this directory.

Every file is a single cello part. The generator only saves typing XML: the helpers add up the
duration of every measure and fail when it differs from the time signature (except in measures
marked `check=False`), so a typo cannot silently produce an inconsistent score. The expected
drawing of each fixture is reviewed in its golden, never produced by the code under test.
The output is deterministic: no timestamps, no randomness, fixed element order.
"""
import itertools
import os
import re
from fractions import Fraction as F

HERE = os.path.dirname(os.path.abspath(__file__))
HEAD = (
    '<?xml version="1.0" encoding="UTF-8"?>\n'
    '<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" '
    '"http://www.musicxml.org/dtds/partwise.dtd">\n'
)

# Note types in quarter notes, and the number of beams each carries.
TYPE_Q = {
    "breve": F(8), "whole": F(4), "half": F(2), "quarter": F(1), "eighth": F(1, 2),
    "16th": F(1, 4), "32nd": F(1, 8), "64th": F(1, 16), "128th": F(1, 32),
}
BEAM_LEVELS = {"eighth": 1, "16th": 2, "32nd": 3, "64th": 4, "128th": 5}
CLEFS = {  # sign, line, octave change
    "bass": ("F", 4, 0), "tenor": ("C", 4, 0), "treble": ("G", 2, 0), "treble8vb": ("G", 2, -1),
}
STEPS = "CDEFGAB"
SHARP_ORDER = "FCGDAEB"
FLAT_ORDER = "BEADGCF"
ALTER_CHARS = {2: "##", 1: "#", 0: "", -1: "b", -2: "bb"}
PITCH_RE = re.compile(r"^([A-G])(##|#|bb|b)?(-?\d)$")


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def pitch_str(step, alter, octave):
    return "%s%s%d" % (step, ALTER_CHARS[alter], octave)


def parse_pitch(p):
    m = PITCH_RE.match(p)
    assert m, "bad pitch %r" % p
    alter = {None: 0, "#": 1, "##": 2, "b": -1, "bb": -2}[m.group(2)]
    return m.group(1), alter, int(m.group(3))


def key_alter(fifths, step):
    if fifths > 0 and step in SHARP_ORDER[:fifths]:
        return 1
    if fifths < 0 and step in FLAT_ORDER[:-fifths]:
        return -1
    return 0


def scale(start, count, fifths=0):
    """`count` ascending diatonic pitches from the step and octave of `start`, in the key."""
    step, _, octave = parse_pitch(start)
    i = STEPS.index(step)
    out = []
    for k in range(count):
        s = STEPS[(i + k) % 7]
        out.append(pitch_str(s, key_alter(fifths, s), octave + (i + k) // 7))
    return out


def cycle(items, count):
    return [items[i % len(items)] for i in range(count)]


# ----- notes -----------------------------------------------------------------------------------
class N:
    """One <note>: a pitched note, a chord member, a grace note or a rest."""

    def __init__(self, pitch=None, typ="quarter", dots=0, *, rest=False, whole=False, voice=1,
                 chord=False, grace=None, acc=None, stem=None, tie=None, tuplet=None, string=None,
                 fingering=None, thumb=False, notations="", lyric=None, dur=None):
        self.rest, self.whole, self.voice, self.chord = rest, whole, voice, chord
        self.typ, self.dots, self.grace = typ, dots, grace  # grace: None, "slash" or "plain"
        self.acc, self.stem, self.tie, self.tuplet = acc, stem, tie, tuplet
        self.string, self.fingering, self.thumb = string, fingering, thumb
        self.notations, self.lyric, self.dur_override = notations, lyric, dur
        self.beams = []      # (level, kind)
        self.tuplet_marks = []  # (type, bracket)
        if not rest:
            self.step, self.alter, self.octave = parse_pitch(pitch)

    def dur(self):
        if self.grace:
            return F(0)
        if self.dur_override is not None:
            return self.dur_override
        d = TYPE_Q[self.typ] * (2 - F(1, 2 ** self.dots))
        if self.tuplet:
            d = d * self.tuplet[1] / self.tuplet[0]
        return d

    def xml(self, divisions):
        x = "<note>"
        if self.grace:
            x += '<grace slash="yes"/>' if self.grace == "slash" else "<grace/>"
        if self.chord:
            x += "<chord/>"
        if self.rest:
            x += '<rest measure="yes"/>' if self.whole else "<rest/>"
        else:
            x += "<pitch><step>%s</step>" % self.step
            if self.alter:
                x += "<alter>%d</alter>" % self.alter
            x += "<octave>%d</octave></pitch>" % self.octave
        if not self.grace:
            d = self.dur() * divisions
            assert d.denominator == 1, "duration %s of a %s is not whole at %d divisions" % (
                self.dur(), self.typ, divisions)
            x += "<duration>%d</duration>" % d
        if self.tie in ("stop", "both"):
            x += '<tie type="stop"/>'
        if self.tie in ("start", "both"):
            x += '<tie type="start"/>'
        x += "<voice>%d</voice>" % self.voice
        if not self.whole:
            x += "<type>%s</type>" % self.typ
        x += "<dot/>" * self.dots
        if self.acc:
            x += "<accidental>%s</accidental>" % self.acc
        if self.tuplet:
            x += ("<time-modification><actual-notes>%d</actual-notes>"
                  "<normal-notes>%d</normal-notes></time-modification>" % self.tuplet)
        if self.stem:
            x += "<stem>%s</stem>" % self.stem
        for level, kind in self.beams:
            x += '<beam number="%d">%s</beam>' % (level, kind)
        nt = ""
        if self.tie in ("stop", "both"):
            nt += '<tied type="stop"/>'
        if self.tie in ("start", "both"):
            nt += '<tied type="start"/>'
        for typ, bracket in self.tuplet_marks:
            nt += '<tuplet type="%s"%s/>' % (
                typ, "" if bracket is None else ' bracket="%s"' % ("yes" if bracket else "no"))
        nt += self.notations
        tech = ""
        if self.string is not None:
            tech += "<string>%d</string>" % self.string
        if self.fingering is not None:
            tech += "<fingering>%d</fingering>" % self.fingering
        if self.thumb:
            tech += "<thumb-position/>"
        if tech:
            nt += "<technical>%s</technical>" % tech
        if nt:
            x += "<notations>%s</notations>" % nt
        if self.lyric:
            x += "<lyric number=\"1\"><syllabic>single</syllabic><text>%s</text></lyric>" % esc(self.lyric)
        return x + "</note>"


def n(pitch, typ="quarter", dots=0, **kw):
    return N(pitch, typ, dots, **kw)


def r(typ="quarter", dots=0, **kw):
    return N(None, typ, dots, rest=True, **kw)


def mrest(length_q, voice=1):
    """A whole-measure rest of `length_q` quarter notes."""
    return N(None, rest=True, whole=True, dur=F(length_q), voice=voice)


def ch(*items, typ="quarter", dots=0, **common):
    """A chord: pitches low to high; an item may be (pitch, {per-head keywords})."""
    out = []
    for i, it in enumerate(items):
        p, kw = it if isinstance(it, tuple) else (it, {})
        out.append(N(p, typ, dots, chord=i > 0, **{**common, **kw}))
    return out


def run(pitches, typ="quarter", dots=0, **kw):
    return [n(p, typ, dots, **kw) for p in pitches]


def flat(items):
    for it in items:
        if isinstance(it, (list, tuple)):
            yield from flat(it)
        else:
            yield it


def bm(events):
    """Beam a group: each event is a note or a chord (list). Hooks follow the usual rule."""
    evs = [e if isinstance(e, list) else [e] for e in events]
    lv = [BEAM_LEVELS[e[0].typ] for e in evs]
    for i, e in enumerate(evs):
        beams = []
        for k in range(1, lv[i] + 1):
            prev = i > 0 and lv[i - 1] >= k
            nxt = i + 1 < len(evs) and lv[i + 1] >= k
            if prev and nxt:
                kind = "continue"
            elif nxt:
                kind = "begin"
            elif prev:
                kind = "end"
            else:
                kind = "forward hook" if i == 0 else "backward hook"
            beams.append((k, kind))
        for x in e:
            x.beams = beams
    return evs


def tp(events, actual=3, normal=2, bracket=True):
    """Make a group a tuplet; the bracket mark goes on the first and last note."""
    evs = [e if isinstance(e, list) else [e] for e in events]
    for e in evs:
        for x in e:
            x.tuplet = (actual, normal)
    evs[0][0].tuplet_marks.append(("start", bracket))
    evs[-1][0].tuplet_marks.append(("stop", bracket))
    return evs


def tied(events, tie):
    for x in flat(events):
        x.tie = tie
    return events


def beat_notes(ts, pitches):
    """One measure of unit notes for a time signature; eighth groups are beamed in threes."""
    beats, bt = ts
    typ = {2: "half", 4: "quarter", 8: "eighth", 16: "16th"}[bt]
    notes = [n(p, typ) for p in cycle(pitches, beats)]
    if bt == 8 and beats % 3 == 0:
        return [bm(notes[i:i + 3]) for i in range(0, beats, 3)]
    return notes


# ----- attributes, barlines, directions ---------------------------------------------------------
class A:
    """An <attributes> element."""

    def __init__(self, divisions=None, fifths=None, mode=None, ts=None, clef=None):
        self.divisions, self.fifths, self.mode, self.ts, self.clef = divisions, fifths, mode, ts, clef

    def xml(self):
        x = "<attributes>"
        if self.divisions is not None:
            x += "<divisions>%d</divisions>" % self.divisions
        if self.fifths is not None:
            x += "<key><fifths>%d</fifths>" % self.fifths
            if self.mode:
                x += "<mode>%s</mode>" % self.mode
            x += "</key>"
        if self.ts is not None:
            x += "<time><beats>%d</beats><beat-type>%d</beat-type></time>" % self.ts
        if self.clef:
            sign, line, octave = CLEFS[self.clef]
            x += "<clef><sign>%s</sign><line>%d</line>" % (sign, line)
            if octave:
                x += "<clef-octave-change>%d</clef-octave-change>" % octave
            x += "</clef>"
        return x + "</attributes>"


class Raw:
    def __init__(self, xml):
        self.xml = xml


class Back:
    """A <backup> to the start of the measure, to write the next voice."""


def bl(loc, style=None, repeat=None, ending=None, times=None):
    x = '<barline location="%s">' % loc
    if style:
        x += "<bar-style>%s</bar-style>" % style
    if ending:
        x += '<ending number="%s" type="%s"/>' % ending
    if repeat:
        x += '<repeat direction="%s"%s/>' % (repeat, (' times="%d"' % times) if times else "")
    return Raw(x + "</barline>")


def direction(inner, placement="above"):
    return Raw('<direction placement="%s"><direction-type>%s</direction-type></direction>' % (
        placement, inner))


def words(text):
    return direction("<words>%s</words>" % esc(text))


def dynamics(mark):
    return direction("<dynamics><%s/></dynamics>" % mark, "below")


def wedge(kind):
    return direction('<wedge type="%s"/>' % kind, "below")


# ----- the score ---------------------------------------------------------------------------------
class Score:
    def __init__(self, title):
        self.title = title
        self.measures = []
        self.divisions = None
        self.ts = None

    def add(self, *items, check=True):
        num = len(self.measures) + 1
        for it in flat(items):
            if isinstance(it, A):
                if it.divisions is not None:
                    self.divisions = it.divisions
                if it.ts is not None:
                    self.ts = it.ts
        assert self.divisions and self.ts, "measure %d: no divisions or time signature yet" % num
        expected = F(self.ts[0] * 4, self.ts[1])
        lines = []
        pos, ends, voice_seen = F(0), [], None
        for it in flat(items):
            if isinstance(it, A):
                lines.append(it.xml())
            elif isinstance(it, Raw):
                lines.append(it.xml)
            elif isinstance(it, Back):
                ends.append(pos)
                lines.append("<backup><duration>%d</duration></backup>" % (pos * self.divisions))
                pos = F(0)
            else:
                lines.append(it.xml(self.divisions))
                if not it.chord:
                    pos += it.dur()
        ends.append(pos)
        if check:
            for e in ends:
                assert e == expected, "measure %d: a voice has %s quarters, expected %s" % (
                    num, e, expected)
        body = "".join("\n    " + ln for ln in lines)
        self.measures.append('  <measure number="%d">%s\n  </measure>\n' % (num, body))
        return self

    def xml(self):
        return (HEAD + '<score-partwise version="4.0">\n'
                "  <work><work-title>%s</work-title></work>\n"
                '  <part-list><score-part id="P1"><part-name>Cello</part-name></score-part></part-list>\n'
                '  <part id="P1">\n%s  </part>\n</score-partwise>\n') % (
                    esc(self.title), "".join(self.measures))


def write(name, score):
    with open(os.path.join(HERE, name), "w", encoding="utf-8", newline="\n") as f:
        f.write(score.xml())


# ----- fixtures ----------------------------------------------------------------------------------
def clefs():
    s = Score("Clefs")
    s.add(A(24, 0, ts=(4, 4), clef="bass"), run(["C2", "G2", "E3", "C3"]))
    s.add(A(clef="tenor"), run(["F3", "A3", "C4", "E4"]))
    s.add(A(clef="treble"), run(["G3", "B3", "D4", "G4"]))
    s.add(A(clef="treble8vb"), run(["C4", "E4", "G4", "C5"]))
    # changes inside measures, on a beat and between eighths
    s.add(A(clef="bass"), run(["C3", "E3"]), A(clef="tenor"), run(["G3", "C4"]))
    s.add(run(["E4", "D4"]), A(clef="treble"), run(["B3", "G3"]))
    s.add(run(["A3"]), bm(run(["B3", "C4"], "eighth")), A(clef="treble8vb"),
          bm(run(["D4", "E4", "F4", "G4"], "eighth")))
    s.add(A(clef="bass"), run(["D3", "F3"]), A(clef="treble8vb"), run(["A4", "C5"]))
    s.add(A(clef="treble"), run(["E4", "G4", "B4", "D5"]))
    s.add(A(clef="bass"), run(["G2", "D3", "A2", "E3"]))
    s.add(A(clef="tenor"), run(["B3", "A3"]), A(clef="bass"), run(["G3", "F3"]))
    s.add(A(clef="treble8vb"), run(["G3", "C4", "E4", "G4"]), bl("right", "light-heavy"))
    return s


def keys_times():
    s = Score("Keys and Times")
    plan = [  # fifths, mode, time (None = unchanged)
        (0, None, (4, 4)), (7, None, (3, 4)), (3, None, None), (None, None, (6, 8)),
        (0, None, (2, 2)), (-7, None, (5, 4)), (-2, None, None), (5, None, (12, 8)),
        (-4, None, None), (0, None, (9, 8)), (2, "minor", (2, 4)), (1, None, None),
        (0, None, (3, 8)), (-1, None, (4, 4)),
    ]
    fifths, ts = 0, (4, 4)
    for i, (f, mode, t) in enumerate(plan):
        a = A(24 if i == 0 else None, f, mode, t, "bass" if i == 0 else None)
        fifths = f if f is not None else fifths
        ts = t or ts
        s.add(a, beat_notes(ts, scale("D3", 7, fifths)))
    return s


def durations():
    s = Score("Durations")
    i = itertools.cycle(scale("C3", 7))
    nx = lambda: next(i)  # noqa: E731
    s.add(A(128, 0, ts=(8, 4), clef="bass"), n(nx(), "breve"))
    s.add(r("breve"))
    s.add(A(ts=(4, 4)), n(nx(), "whole"))
    s.add(r("whole"))
    s.add(A(ts=(6, 4)), n(nx(), "whole", 1))
    s.add(A(ts=(7, 4)), n(nx(), "whole", 2))
    s.add(A(ts=(12, 4)), n(nx(), "breve", 1))
    s.add(A(ts=(4, 4)), n(nx(), "half"), r("half"))
    s.add(n(nx()), r(), n(nx()), r())
    s.add([[n(nx(), "eighth"), r("eighth")] for _ in range(4)])
    s.add(A(ts=(2, 4)), [[n(nx(), "16th"), r("16th")] for _ in range(4)])
    s.add(A(ts=(1, 4)), [[n(nx(), "32nd"), r("32nd")] for _ in range(4)])
    s.add(A(ts=(1, 8)), [[n(nx(), "64th"), r("64th")] for _ in range(4)])
    s.add(A(ts=(1, 16)), [[n(nx(), "128th"), r("128th")] for _ in range(4)])
    s.add(A(ts=(4, 4)), n(nx(), "half", 1), r("quarter"))
    s.add(n(nx(), "quarter", 1), n(nx(), "eighth"), n(nx(), "eighth", 1), n(nx(), "16th"), r("quarter"))
    s.add(n(nx(), "half", 2), r("eighth"))
    s.add(n(nx(), "quarter", 2), n(nx(), "16th"), r("quarter", 2), r("16th"))
    s.add(A(ts=(2, 4)), n(nx(), "16th", 1), n(nx(), "32nd"), n(nx(), "16th", 2), n(nx(), "64th"),
          r("eighth", 2), n(nx(), "32nd"))
    s.add(A(ts=(1, 16)), [n(nx(), "128th", 2) for _ in range(4)], r("128th"))
    s.add(A(ts=(4, 4)), n(nx(), "half", 1), n(nx(), "quarter"))
    s.add(r("half", 1), r("quarter"))
    s.add(r("eighth", 1), r("16th"), n(nx(), "eighth", 1), n(nx(), "16th"), r("half"), bl("right", "light-heavy"))
    return s


def beams():
    s = Score("Beams")
    c = scale("C3", 14)
    # eighths, two groups of four
    s.add(A(24, 0, ts=(4, 4), clef="bass"), bm(run(c[0:4], "eighth")), bm(run(c[4:8], "eighth")))
    # eighths in groups of two and six
    s.add(bm(run(c[0:2], "eighth")), bm(run(c[2:8], "eighth")))
    # sixteenths, four groups of four, two levels
    s.add([bm(run(c[k:k + 4], "16th")) for k in (0, 2, 4, 2)])
    # thirty-seconds, groups of eight, three levels
    s.add(A(ts=(2, 4)), bm(run(cycle(c[0:6], 8), "32nd")), bm(run(cycle(c[2:9], 8), "32nd")))
    # hooks: dotted eighth + sixteenth, sixteenth + dotted eighth, sixteenth-eighth-sixteenth,
    # dotted sixteenth + thirty-second (twice, one group)
    s.add(A(ts=(4, 4)),
          bm([n(c[0], "eighth", 1), n(c[1], "16th")]),
          bm([n(c[2], "16th"), n(c[3], "eighth", 1)]),
          bm([n(c[4], "16th"), n(c[5], "eighth"), n(c[6], "16th")]),
          bm([n(c[3], "16th", 1), n(c[4], "32nd"), n(c[5], "16th", 1), n(c[6], "32nd")]))
    # eighth + two sixteenths, two sixteenths + eighth, a mixed group, two eighths
    s.add(bm([n(c[0], "eighth"), n(c[1], "16th"), n(c[2], "16th")]),
          bm([n(c[3], "16th"), n(c[4], "16th"), n(c[5], "eighth")]),
          bm([n(c[2], "eighth"), n(c[3], "32nd"), n(c[4], "32nd"), n(c[5], "16th")]),
          bm([n(c[6], "eighth"), n(c[5], "eighth")]))
    # steep groups: the slope clamp
    s.add(bm(run(["C2", "G2", "D3", "A3"], "eighth")), bm(run(["A4", "D4", "G3", "C3"], "eighth")))
    s.add(bm(run(["C2", "C4", "C2", "C4"], "16th")), bm(run(["G4", "G2", "G4", "G2"], "16th")),
          bm(run(["D2", "A4"], "eighth")), bm(run(["E4", "E2"], "eighth")))
    # explicit stems: up on low notes, down on high notes, mixed in a group, and on flags
    s.add(bm(run(c[0:4], "eighth", stem="up")), bm(run(["A3", "B3", "C4", "D4"], "eighth", stem="down")))
    s.add(bm([n("C3", "eighth", stem="down"), n("E3", "eighth", stem="down"),
              n("G3", "eighth", stem="down"), n("C4", "eighth", stem="down")]),
          bm([n("D4", "eighth", stem="up"), n("B3", "eighth", stem="up"),
              n("G3", "eighth", stem="up"), n("E3", "eighth", stem="up")]))
    # unbeamed notes with flags, up and down, with explicit stems
    s.add(n("D3", "eighth"), n("A3", "eighth"), n("E3", "16th"), n("B3", "16th"),
          n("F3", "32nd"), n("C4", "32nd"), n("C3", "eighth", stem="up"), n("E4", "16th", stem="down"),
          r("quarter"), r("eighth"))
    # a beamed chord group (double stops)
    s.add(bm([ch("C3", "G3", typ="eighth"), ch("D3", "A3", typ="eighth"),
              ch("E3", "B3", typ="eighth"), ch("F3", "C4", typ="eighth")]),
          bm([ch("G2", "D3", typ="16th"), ch("A2", "E3", typ="16th"),
              ch("B2", "F3", typ="16th"), ch("C3", "G3", typ="16th"),
              ch("D3", "A3", typ="16th"), ch("E3", "B3", typ="16th"),
              ch("F3", "C4", typ="16th"), ch("G3", "D4", typ="16th")]))
    s.add(bl("right", "light-heavy"), run(["C3"], "whole"))
    return s


def tuplets():
    s = Score("Tuplets")
    c = scale("D3", 14)
    e = lambda ps, **kw: run(ps, "eighth", **kw)  # noqa: E731
    # beamed eighth triplets without brackets
    s.add(A(120, 0, ts=(4, 4), clef="bass"),
          [tp(bm(e(c[k:k + 3])), bracket=False) for k in (0, 1, 2, 3)])
    # beamed with brackets, then an unbeamed quarter triplet with a bracket
    s.add([tp(bm(e(c[k:k + 3])), bracket=True) for k in (2, 4)],
          tp(run(c[0:3], "quarter"), bracket=True))
    # unbeamed eighth triplets: bracket, bracket, no bracket, then a quarter
    s.add(tp(e(c[0:3]), bracket=True), tp(e(c[3:6]), bracket=True), tp(e(c[2:5]), bracket=False),
          n("D3"))
    # sextuplet of sixteenths (6 in the time of 4), twice, and an eighth triplet pair
    s.add(tp(bm(run(c[0:6], "16th")), 6, 4), tp(bm(run(c[1:7], "16th")), 6, 4),
          tp(bm(e(c[0:3])), bracket=True), n("D3"))
    # quintuplets of sixteenths
    s.add(tp(bm(run(c[0:5], "16th")), 5, 4), tp(bm(run(c[2:7], "16th")), 5, 4),
          n("E3", "half"))
    # triplets with rests
    s.add(tp([n(c[0], "eighth"), r("eighth"), n(c[2], "eighth")]),
          tp([r("eighth"), n(c[3], "eighth"), n(c[4], "eighth")]),
          tp([n(c[1], "quarter"), r("quarter"), n(c[3], "quarter")]))
    # half-note triplet over the whole measure
    s.add(tp(run(c[0:3], "half"), bracket=True))
    # triplets mixed with plain notes and dotted notes
    s.add(n(c[0], "quarter", 1), n(c[1], "eighth"), tp(bm(e(c[2:5]))), n(c[5], "quarter"),
          bl("right", "light-heavy"))
    return s


def ledger_lines():
    s = Score("Ledger Lines")
    s.add(A(24, 0, ts=(4, 4), clef="bass"), run(["C2", "B1", "A1", "G1"]))
    s.add(run(["F1", "D2", "E2", "C2"]))
    s.add(run(["C4", "E4", "G4", "B4"]))
    s.add(run(["B3", "A3", "D4", "F4"]))
    s.add(A(clef="treble"), run(["A5", "C6", "E6", "G6"]))
    s.add(run(["B6", "D7", "E7", "F6"]))
    s.add(run(["C4", "A3", "F3", "D3"]))
    s.add(run(["B3", "G3", "E4", "C5"]))
    s.add(bm(run(["A5", "B5", "C6", "D6"], "eighth")), bm(run(["E6", "F6", "G6", "A6"], "eighth")))
    s.add(ch("G5", "C6"), ch("B5", "E6"), ch("D6", "G6"), ch("F6", "B6"))
    s.add(A(clef="bass"), ch("C2", "G2"), ch("B1", "F2"), ch("A1", "E2", "C3"), ch("F1", "C2", "G2", "D3"))
    s.add(ch("A3", "C4", "E4"), ch("G3", "B3", "D4", "F4"), ch("C4", "G4"), ch("E4", "B4"))
    s.add(A(clef="tenor"), run(["F4", "A4", "C5", "E5"]))
    s.add(run(["D3", "B2", "G2", "E2"]))
    s.add(A(clef="treble8vb"), run(["A5", "C6", "E6", "G6"]))
    s.add(run(["F3", "D3", "B2", "G2"]), bl("right", "light-heavy"))
    return s


def accidentals():
    s = Score("Accidentals")
    # derived accidentals: none written
    s.add(A(2, 0, ts=(4, 4), clef="bass"), n("C3"), n("F#3"), n("F#3"), n("F3"))
    # printed accidentals, including a courtesy natural
    s.add(n("C#3", acc="sharp"), n("E3", acc="natural"), n("Bb2", acc="flat"), n("F##3", acc="double-sharp"))
    s.add(n("Dbb3", acc="flat-flat"), n("A#2", acc="sharp"), n("A2", acc="natural"), n("G2"))
    # accidental "other": drawn as the one matching the alteration
    s.add(n("C#3", acc="other"), n("Db3", acc="other"), n("E3", acc="other"), n("F#3", acc="other"))
    # tied continuation across a barline: no accidental on the continuation
    s.add(n("C3"), n("D3"), n("F#3", "half", tie="start"))
    s.add(n("F#3", "half", tie="stop"), n("F3"), n("F#3"))
    # a tie chain over three measures, with a printed accidental on the first note only
    s.add(n("G#2", "whole", tie="start", acc="sharp"))
    s.add(n("G#2", "whole", tie="both"))
    s.add(n("G#2", "half", tie="stop"), n("G2"), n("G#2"))
    # memory is per step and octave
    s.add(n("F#3"), n("F#2"), n("F3"), n("F2"))
    # in a key signature: in-key notes need none, others need naturals or sharps
    s.add(A(fifths=3), n("F#3"), n("F3"), n("C#3"), n("C3"))
    s.add(A(fifths=-2), n("Bb2"), n("B2"), n("Eb3"), n("E3"))
    # printed redundant accidental, and an accidental on a short note after a rest
    s.add(A(fifths=0), n("C3", acc="natural"), r("quarter"), n("Bb2", "eighth"), n("Bb2", "eighth"),
          n("B2", "quarter"), bl("right", "light-heavy"))
    return s


def double_stops():
    s = Score("Double Stops")
    s.add(A(24, 0, ts=(4, 4), clef="bass"),
          ch("C3", "G3"), ch("D3", "A3"), ch("E3", "B3"), ch("F3", "C4"))
    s.add(ch("C3", "E3"), ch("C3", "A3"), ch("C3", "C4"), ch("D3", "F3"))
    # seconds, and a cluster of three seconds
    s.add(ch("C3", "D3"), ch("E3", "F3"), ch("G3", "A3"), ch("B3", "C4", "D4"))
    # three- and four-note chords, a second inside a triad
    s.add(ch("C3", "E3", "G3"), ch("C3", "D3", "G3"), ch("C2", "G2", "D3", "A3", typ="half"))
    # accidentals side by side, printed and derived
    s.add(ch(("C#3", {"acc": "sharp"}), ("D#3", {"acc": "sharp"})),
          ch(("Bb2", {"acc": "flat"}), "C3"),
          ch("Ab2", "C3", "Eb3"),
          ch("F#2", "A#2", "C#3", "E#3"))
    # beamed double stops
    s.add(bm([ch("C3", "G3", typ="eighth"), ch("D3", "A3", typ="eighth"),
              ch("E3", "B3", typ="eighth"), ch("D3", "A3", typ="eighth")]),
          bm([ch("C3", "E3", typ="eighth"), ch("D3", "F3", typ="eighth"),
              ch("E3", "G3", typ="eighth"), ch("F3", "A3", typ="eighth")]))
    # tied double stops, across a barline
    s.add(ch("D3", "A3", typ="half"), ch("C3", "G3", typ="half", tie="start"))
    s.add(ch("C3", "G3", typ="half", tie="stop"), ch("E3", "B3", typ="half"))
    # stems of a double stop: both explicit
    s.add(ch("C3", "G3", stem="down"), ch("C3", "G3", stem="up"), ch("A3", "E4"), ch("D3", "D4"))
    s.add(A(clef="treble"), ch("E4", "G4", "B4"), ch("D4", "F#4", "A4", "C5"), ch("G4", "A4"), ch("B4", "C5"),
          bl("right", "light-heavy"))
    return s


def grace():
    s = Score("Grace Notes")
    s.add(A(24, 0, ts=(4, 4), clef="bass"),
          n("D3", "eighth", grace="slash"), n("C3"), n("E3"), n("F3"), n("G3"))
    s.add(n("D3", "eighth", grace="plain"), n("C3"), n("E3"), n("F3"), n("G3"))
    # several graces before one note, beamed and not
    s.add(bm([n("B2", "16th", grace="slash"), n("C3", "16th", grace="slash"), n("D3", "16th", grace="slash")]),
          n("E3"), n("F3"), n("G3"), n("A3"))
    s.add(n("D3", "eighth", grace="plain"), n("E3", "eighth", grace="plain"), n("C3", "half"),
          n("G3", "eighth", grace="slash"), n("A3", "eighth", grace="slash"), n("F3", "half"))
    # before a chord, with an accidental, and before the first note after a barline
    s.add(n("F#3", "eighth", grace="slash", acc="sharp"), ch("C3", "G3", "E4"), n("D3"), n("E3"), n("F3"))
    s.add(bm([n("C#3", "16th", grace="plain", acc="sharp"), n("D3", "16th", grace="plain"),
              n("E3", "16th", grace="plain"), n("F3", "16th", grace="plain")]),
          n("D3", "half"), n("G2", "half"))
    # grace before an eighth in a beamed group, and before a rest-adjacent note
    s.add(bm([n("C3", "eighth"), n("E3", "eighth", grace="slash"), n("D3", "eighth"),
              n("E3", "eighth"), n("F3", "eighth")]),
          r("quarter"), n("G3", "eighth", grace="plain"), n("A3", "quarter"))
    s.add(n("G3", "whole"), bl("right", "light-heavy"))
    return s


def two_voices():
    s = Score("Two Voices")
    up = lambda ps, typ="quarter", **kw: run(ps, typ, **kw)  # noqa: E731
    # default stems
    s.add(A(24, 0, ts=(4, 4), clef="bass"),
          up(["A3", "B3", "C4", "B3"]), Back(), up(["C3", "E3"], "half", voice=2))
    # explicit stems
    s.add(up(["E4", "D4", "C4", "D4"], stem="up"), Back(),
          up(["A2", "G2", "F2", "G2"], stem="down", voice=2))
    # the same offsets in both voices, a unison and a second
    s.add(up(["C4", "D4", "E4", "F4"]), Back(), up(["C4", "C3", "D4", "E3"], voice=2))
    # rests at the same offset in both voices
    s.add(n("C4"), r(), n("E4", "half"), Back(), n("C3", voice=2), r(voice=2), n("G2", "half", voice=2))
    # a whole-measure rest in the lower voice, then in the upper voice
    s.add(up(["E4", "D4", "C4", "B3"]), Back(), mrest(4, voice=2))
    s.add(mrest(4), Back(), up(["C3", "D3", "E3", "F3"], voice=2))
    # beamed eighths over quarters
    s.add(bm(up(["E4", "F4", "G4", "F4"], "eighth")), bm(up(["E4", "D4", "C4", "D4"], "eighth")),
          Back(), up(["C3", "G2", "C3", "E3"], voice=2))
    # dotted rhythms in different voices
    s.add(n("A3", "quarter", 1), n("G3", "eighth"), n("F3", "half"), Back(),
          n("C3", "half", 1, voice=2), n("D3", "quarter", voice=2))
    # a chord in the upper voice over single notes
    s.add(ch("E3", "A3", "C4"), ch("D3", "G3", "B3"), n("C4", "half"), Back(),
          n("A2", "half", voice=2), n("G2", "half", voice=2))
    # a rest and a note with stems to the other side
    s.add(r("half"), n("E4", "half"), Back(), n("C3", "half", voice=2), r("half", voice=2), bl("right", "light-heavy"))
    return s


def ties():
    s = Score("Ties")
    s.add(A(24, 0, ts=(4, 4), clef="bass"),
          n("G2", tie="start"), n("G2", tie="stop"), n("D3", "half", tie="start"))
    # across a barline, then a tie that is never finished and is followed by another note
    s.add(n("D3", tie="stop"), n("E3"), n("F3"), n("A2", tie="start"))
    # a chain of ties over many barlines, each measure ending in a tie and the next starting
    # with its end, so that any system break at 360 px falls in the middle of a tie
    pitches = ["D3", "G3", "B3", "F3", "A2", "C4", "E3", "G2", "A3", "D3"]
    eighths = scale("C3", 14)
    prev = None
    for k, p in enumerate(pitches):
        first = n("C3") if prev is None else n(prev, tie="stop")
        s.add(first, bm(run(eighths[k:k + 4], "eighth")), n(p, tie="start"))
        prev = p
    # a long note tied over two barlines, then the end of the score with an unfinished tie
    s.add(n(prev, "half", tie="stop"), n("A3", "half", tie="start"))
    s.add(n("A3", "whole", tie="both"))
    s.add(n("A3", "half", tie="stop"), n("F3"), n("E3", tie="start"), bl("right", "light-heavy"))
    return s


def barlines_repeats():
    s = Score("Barlines and Repeats")
    q = lambda k: run(scale("C3", 12)[k:k + 4])  # noqa: E731
    s.add(A(24, 0, ts=(4, 4), clef="bass"), q(0), bl("right", "regular"))
    s.add(q(1), bl("right", "light-light"))
    s.add(bl("left", "heavy-light", "forward"), q(2))
    s.add(q(3), bl("right", "light-heavy", "backward"))
    # back-to-back repeats: an end repeat followed by a start repeat at every barline
    for k in range(6):
        s.add(bl("left", "heavy-light", "forward"), q(k % 3), bl("right", "light-heavy", "backward"))
    # a repeat with a count, a double barline and a final barline
    s.add(bl("left", "heavy-light", "forward"), q(1))
    s.add(q(2), bl("right", "light-heavy", "backward", times=3))
    s.add(q(0), bl("right", "light-light"))
    s.add(q(1), bl("right", "light-heavy"))
    return s


def endings():
    s = Score("Endings")
    q = lambda k: run(scale("C3", 12)[k:k + 4])  # noqa: E731
    # section A: a first ending over six measures (a bracket over a system break), a second open
    s.add(A(24, 0, ts=(4, 4), clef="bass"), bl("left", "heavy-light", "forward"), q(0))
    s.add(q(1))
    s.add(bl("left", ending=("1", "start")), q(2))
    for k in range(3, 7):
        s.add(q(k % 5))
    s.add(q(4), bl("right", "light-heavy", "backward", ending=("1", "stop")))
    s.add(bl("left", ending=("2", "start")), q(1))
    s.add(q(2), bl("right", ending=("2", "discontinue")))
    # section B: single-measure endings, closed and open, then a closed third ending
    s.add(bl("left", "heavy-light", "forward"), q(3))
    s.add(q(4))
    s.add(bl("left", ending=("1", "start")), q(0), bl("right", "light-heavy", "backward", ending=("1", "stop")))
    s.add(bl("left", ending=("2", "start")), q(1), bl("right", ending=("2", "discontinue")))
    s.add(bl("left", ending=("3", "start")), q(2), bl("right", "light-heavy", ending=("3", "stop")))
    return s


def markings():
    s = Score("Markings")
    s.add(A(24, 0, ts=(4, 4), clef="bass"),
          n("A3", string=1), n("D3", string=2), n("G2", string=3), n("C2", string=4))
    s.add(n("C2", fingering=0), n("D2", fingering=1), n("E2", fingering=2), n("F2", fingering=3))
    s.add(n("F#2", fingering=4), n("G2", thumb=True), n("A2", fingering=0), n("B2", fingering=3))
    s.add(n("C2", string=4, fingering=0), n("D2", string=4, fingering=1),
          n("E2", string=4, fingering=2), n("F2", string=4, fingering=3))
    s.add(n("G2", string=3, fingering=0), n("A2", string=3, fingering=1),
          n("B2", string=3, fingering=2), n("C3", string=3, fingering=3))
    s.add(n("D3", string=2, fingering=0), n("E3", string=2, fingering=1),
          n("F#3", string=2, fingering=2), n("G3", string=2, fingering=4))
    s.add(n("A3", string=1, fingering=0), n("B3", string=1, thumb=True),
          n("E4", string=1, thumb=True), n("A4", string=1, fingering=1))
    # chords: a mark on each head, on some heads only, and a thumb on one head
    s.add(ch(("C2", {"string": 4, "fingering": 0}), ("G2", {"string": 3, "fingering": 0})),
          ch(("D2", {"string": 4, "fingering": 1}), ("A2", {"string": 3, "fingering": 1})),
          ch(("G2", {"string": 3, "fingering": 0}), ("D3", {"string": 2, "fingering": 0}), ("A3", {"string": 1, "fingering": 0})),
          ch(("C2", {"string": 4}), ("G2", {"fingering": 0}), ("D3", {"string": 2, "thumb": True}), ("A3", {"fingering": 2})))
    s.add(ch(("E3", {"string": 2, "fingering": 2}), ("G3", {"string": 2, "fingering": 4}), typ="half"),
          ch(("A3", {"string": 1, "fingering": 1}), ("C4", {"string": 1, "thumb": True}), typ="half"))
    s.add(n("D4", "half", string=1, fingering=3), n("C4", "half", string=1, thumb=True, fingering=2),
          bl("right", "light-heavy"))
    return s


def ignored(plain=False):
    """Dynamics, slurs, articulations, ornaments, lyrics and text; `plain` leaves them out."""
    title = "Ignored Elements"
    s = Score(title)
    nt = lambda x: "" if plain else x  # noqa: E731
    d = lambda item: [] if plain else item  # noqa: E731
    slur = lambda kind: nt('<slur type="%s" number="1"/>' % kind)  # noqa: E731
    art = lambda *names: nt("<articulations>%s</articulations>" % "".join("<%s/>" % a for a in names))  # noqa: E731
    orn = lambda x: nt("<ornaments>%s</ornaments>" % x)  # noqa: E731
    ly = lambda t: None if plain else t  # noqa: E731
    s.add(A(24, 0, ts=(4, 4), clef="bass"), d(words("Allegro")), d(dynamics("p")),
          n("C3", notations=slur("start") + art("staccato"), lyric=ly("la")),
          n("D3", notations=art("staccato"), lyric=ly("la")),
          n("E3", notations=art("tenuto"), lyric=ly("la")),
          n("F3", notations=slur("stop") + art("accent"), lyric=ly("la")))
    s.add(d(wedge("crescendo")),
          n("G3", notations=orn("<trill-mark/>"), lyric=ly("ti")),
          n("A3", notations=orn("<mordent/>")),
          n("B3", notations=orn("<turn/>")),
          n("C4", notations=slur("start") + art("strong-accent"), lyric=ly("do")),
          d(wedge("stop")))
    s.add(d(dynamics("mf")),
          n("D4", notations=slur("stop") + art("staccatissimo"), lyric=ly("sol")),
          n("C4", notations=orn('<tremolo type="single">3</tremolo>')),
          n("B3", notations=art("accent", "tenuto"), lyric=ly("mi")),
          n("A3", notations=orn("<inverted-mordent/>")))
    s.add(d(words("rit.")), d(wedge("diminuendo")),
          bm([n("G3", "eighth", notations=slur("start")), n("F3", "eighth"),
              n("E3", "eighth", notations=art("staccato")), n("D3", "eighth", notations=slur("stop"))]),
          n("C3", "half", notations=art("tenuto") + orn("<trill-mark/>"), lyric=ly("do")),
          d(wedge("stop")), d(dynamics("f")), bl("right", "light-heavy"))
    return s


def rests_empty():
    s = Score("Rests and Empty Measures")
    s.add(A(24, 0, ts=(4, 4), clef="bass"), mrest(4))
    s.add(A(ts=(3, 4)), mrest(3))
    s.add(A(ts=(6, 8)), mrest(3))
    s.add(A(ts=(2, 2)), mrest(4))
    # an empty measure: no notes and no rests
    s.add(A(ts=(4, 4)), check=False)
    s.add(run(["C3", "D3", "E3", "F3"]))
    # a rest-only passage
    s.add([r("quarter") for _ in range(4)])
    s.add(r("half"), r(), r())
    s.add([r("eighth") for _ in range(8)])
    s.add(r("half", 1), r("quarter"))
    s.add(mrest(4))
    s.add(mrest(4))
    s.add(A(ts=(3, 4)), n("G2", "half", 1))
    s.add(mrest(3))
    s.add(A(ts=(6, 8)), bm(run(["C3", "D3", "E3"], "eighth")), bm(run(["F3", "E3", "D3"], "eighth")))
    s.add(mrest(3), bl("right", "light-heavy"))
    return s


def inconsistent():
    s = Score("Inconsistent Measures")
    c = scale("C3", 8)
    s.add(A(24, 0, ts=(4, 4), clef="bass"), run(c[0:4]))
    s.add(run(c[1:4]), check=False)                       # underfull by a quarter
    s.add(run(c[2:7]), check=False)                       # overfull by a quarter
    s.add(run(c[0:4]))
    s.add(n("C3", "half"), n("E3"), n("G3", "eighth"), check=False)   # underfull by an eighth
    s.add(run(c[0:4]), n("E3", "16th"), check=False)       # overfull by a sixteenth
    s.add(run(c[0:4]), Back(), run(c[4:6], voice=2), check=False)     # second voice underfull
    s.add(run(c[0:2]), n("C3", "half", 1), check=False)    # overfull by a dotted half minus a quarter
    s.add(r("quarter"), r("quarter"), check=False)         # rests only, underfull
    s.add(mrest(2), check=False)                           # whole-measure rest too short for 4/4
    s.add(run(c[0:4]), bl("right", "light-heavy"))
    return s


def wide_measure():
    s = Score("Wide Measure")
    s.add(A(24, 0, ts=(4, 4), clef="bass"), run(["C3", "D3", "E3", "F3"]))
    # 32 thirty-second notes, every one with a printed accidental, four beamed groups of eight
    cyc = [("sharp", 1), ("flat", -1), ("natural", 0), ("double-sharp", 2), ("flat-flat", -2)]
    notes = []
    for i in range(32):
        step = STEPS[(i * 3) % 7]
        octave = 2 + (i * 3) // 7 % 3
        acc, alt = cyc[i % len(cyc)]
        notes.append(n(pitch_str(step, alt, octave), "32nd", acc=acc))
    s.add([bm(notes[k:k + 8]) for k in range(0, 32, 8)])
    s.add(run(["G2", "A2", "B2", "C3"]))
    # sixteenth chords with accidentals
    chords = []
    for i in range(16):
        acc, alt = cyc[i % len(cyc)]
        base = scale("C3", 7)[i % 7]
        st, _, oc = parse_pitch(base)
        chords.append(ch((pitch_str(st, alt, oc), {"acc": acc}),
                         (pitch_str(STEPS[(STEPS.index(st) + 2) % 7], cyc[(i + 1) % 5][1],
                                    oc + (1 if STEPS.index(st) >= 5 else 0)), {"acc": cyc[(i + 1) % 5][0]}),
                         typ="16th"))
    s.add([bm(chords[k:k + 4]) for k in range(0, 16, 4)])
    s.add(n("C3", "whole"), bl("right", "light-heavy"))
    return s


def narrow_eighths():
    s = Score("Narrow Eighths")
    # seven sharps: every step is sharp in the key; a natural or double sharp needs a mark
    def sh(step, octave, **kw):
        return n(pitch_str(step, 1, octave), "eighth", **kw)

    def nat(step, octave):
        return n(pitch_str(step, 0, octave), "eighth", acc="natural")

    def dsh(step, octave):
        return n(pitch_str(step, 2, octave), "eighth", acc="double-sharp")

    def two(a, b):
        return bm(a), bm(b)

    s.add(A(24, 7, ts=(4, 4), clef="bass"),
          bm([sh("C", 3), sh("D", 3), sh("E", 3), sh("F", 3)]), bm([sh("G", 3), sh("A", 3), sh("B", 3), sh("C", 4)]))
    s.add(bm([sh("C", 3), nat("D", 3), sh("E", 3), nat("F", 3)]), bm([sh("G", 3), nat("A", 3), sh("B", 3), nat("C", 4)]))
    s.add(bm([dsh("C", 3), sh("C", 3), dsh("F", 3), sh("F", 3)]), bm([dsh("G", 3), sh("G", 3), nat("G", 3), sh("G", 3)]))
    s.add(bm([nat("B", 2), sh("B", 2), nat("E", 3), sh("E", 3)]), bm([nat("A", 3), nat("B", 3), nat("C", 4), nat("D", 4)]))
    s.add(bm([sh("F", 3), nat("F", 3), sh("F", 3), nat("F", 3)]), bm([dsh("A", 3), nat("A", 3), dsh("D", 4), nat("D", 4)]))
    s.add(bm([sh("E", 3), dsh("E", 3), nat("E", 3), sh("E", 3)]), bm([nat("G", 3), dsh("G", 3), sh("G", 3), nat("G", 3)]))
    # the same notes unbeamed
    s.add(sh("C", 3), nat("D", 3), sh("E", 3), nat("F", 3), sh("G", 3), nat("A", 3), sh("B", 3), nat("C", 4),
          bl("right", "light-heavy"))
    return s


def dense_marks():
    s = Score("Dense Marks")
    # high thumb-position sixteenths in treble clef, a string and a fingering or thumb on each
    hi = ["A5", "B5", "C6", "D6", "E6", "D6", "C6", "B5", "A5", "G5", "A5", "B5", "C6", "E6", "G6", "A6"]
    marks = [dict(string=1, thumb=True) if i % 3 == 0 else dict(string=1, fingering=i % 5) for i in range(16)]
    s.add(A(24, 0, ts=(4, 4), clef="treble"),
          [bm([n(p, "16th", **m) for p, m in list(zip(hi, marks))[k:k + 4]]) for k in range(0, 16, 4)])
    # low notes in bass clef with ledger lines below, beamed, with strings and fingerings
    lo = ["C2", "B1", "A1", "G1", "A1", "B1", "C2", "D2"]
    s.add(A(clef="bass"),
          bm([n(p, "eighth", string=4, fingering=i % 5) for i, p in enumerate(lo[0:4])]),
          bm([n(p, "eighth", string=4, fingering=(i + 1) % 5) for i, p in enumerate(lo[4:8])]))
    # double stops, beamed eighths, with ledger lines above and below, marks on every head
    s.add(bm([ch(("C2", dict(string=4, fingering=0)), ("G2", dict(string=3, fingering=0)), typ="eighth"),
              ch(("B1", dict(string=4, fingering=1)), ("F#2", dict(string=3, fingering=3)), typ="eighth"),
              ch(("A3", dict(string=1, fingering=0)), ("E4", dict(string=1, thumb=True)), typ="eighth"),
              ch(("C4", dict(string=1, fingering=1)), ("G4", dict(string=1, thumb=True)), typ="eighth")]),
          bm([ch(("D3", dict(string=2, fingering=0)), ("A3", dict(string=1, fingering=0)), typ="eighth"),
              ch(("E3", dict(string=2, fingering=1)), ("B3", dict(string=1, fingering=1)), typ="eighth"),
              ch(("F3", dict(string=2, fingering=2)), ("C4", dict(string=1, fingering=2)), typ="eighth"),
              ch(("G3", dict(string=2, fingering=3)), ("D4", dict(string=1, fingering=3)), typ="eighth")]))
    # three- and four-note chords with marks, with accidentals
    s.add(ch(("C2", dict(string=4, fingering=0)), ("G2", dict(string=3, fingering=0)),
             ("D3", dict(string=2, fingering=0)), ("A3", dict(string=1, fingering=0))),
          ch(("F#2", dict(string=4, fingering=4)), ("C#3", dict(string=3, fingering=3)),
             ("A#3", dict(string=2, fingering=2)), acc=None),
          ch(("Bb2", dict(string=3, fingering=3, acc="flat")), ("D3", dict(string=2, fingering=0)),
             ("F3", dict(string=2, fingering=2))),
          ch(("E3", dict(string=2, fingering=1)), ("G#3", dict(string=2, fingering=4, acc="sharp")),
             ("B3", dict(string=1, fingering=1))))
    # tenor clef passage with beams and a thumb
    s.add(A(clef="tenor"),
          bm([n("F4", "eighth", string=1, fingering=1), n("A4", "eighth", string=1, thumb=True),
              n("C5", "eighth", string=1, thumb=True), n("E5", "eighth", string=1, thumb=True)]),
          bm([n("D5", "eighth", string=1, thumb=True), n("B4", "eighth", string=1, fingering=3),
              n("G4", "eighth", string=1, fingering=2), n("E4", "eighth", string=1, fingering=0)]))
    # sixteenths, descending through the staff with every mark kind, stems both ways
    desc = ["E5", "D5", "C5", "B4", "A4", "G4", "F4", "E4", "D4", "C4", "B3", "A3", "G3", "F3", "E3", "D3"]
    s.add(A(clef="bass"),
          [bm([n(p, "16th", string=1 + (k + i) // 6 % 4, fingering=(k + i) % 5)
               for i, p in enumerate(desc[k:k + 4])]) for k in range(0, 16, 4)])
    # accidentals and marks together on beamed eighths
    s.add(bm([n("F#3", "eighth", string=2, fingering=2, acc="sharp"), n("G#3", "eighth", string=2, fingering=4, acc="sharp"),
              n("Ab3", "eighth", string=1, fingering=0, acc="flat"), n("Bb3", "eighth", string=1, fingering=1, acc="flat")]),
          bm([n("C#4", "eighth", string=1, fingering=2, acc="sharp"), n("D#4", "eighth", string=1, fingering=3, acc="sharp"),
              n("E4", "eighth", string=1, thumb=True, acc="natural"), n("F4", "eighth", string=1, thumb=True)]),
          bl("right", "light-heavy"))
    return s


def gen():
    write("clefs.musicxml", clefs())
    write("keys_times.musicxml", keys_times())
    write("durations.musicxml", durations())
    write("beams.musicxml", beams())
    write("tuplets.musicxml", tuplets())
    write("ledger_lines.musicxml", ledger_lines())
    write("accidentals.musicxml", accidentals())
    write("double_stops.musicxml", double_stops())
    write("grace.musicxml", grace())
    write("two_voices.musicxml", two_voices())
    write("ties.musicxml", ties())
    write("barlines_repeats.musicxml", barlines_repeats())
    write("endings.musicxml", endings())
    write("markings.musicxml", markings())
    write("ignored.musicxml", ignored())
    write("ignored_plain.musicxml", ignored(plain=True))
    write("rests_empty.musicxml", rests_empty())
    write("inconsistent.musicxml", inconsistent())
    write("wide_measure.musicxml", wide_measure())
    write("narrow_eighths.musicxml", narrow_eighths())
    write("dense_marks.musicxml", dense_marks())


if __name__ == "__main__":
    gen()
