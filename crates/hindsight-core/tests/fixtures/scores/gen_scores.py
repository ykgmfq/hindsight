"""Writes the hand-designed MusicXML test scores in this directory."""
import os
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
HEAD = (
    '<?xml version="1.0" encoding="UTF-8"?>\n'
    '<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" '
    '"http://www.musicxml.org/dtds/partwise.dtd">\n'
)

STEP_SEMI = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def note(step, octave, dur, typ="quarter", alter=0, voice=1, chord=False, grace=False,
         tie=None, technical=None, ornaments=None, tuplet=False, notations_extra="", rest=False,
         dot=False, stem=None, beams=(), accidental=None, rest_measure=False, slash=False, lyric=None):
    x = "<note>"
    if grace:
        x += '<grace slash="yes"/>' if slash else "<grace/>"
    if chord:
        x += "<chord/>"
    if rest:
        x += '<rest measure="yes"/>' if rest_measure else "<rest/>"
    else:
        x += "<pitch><step>%s</step>" % step
        if alter:
            x += "<alter>%d</alter>" % alter
        x += "<octave>%d</octave></pitch>" % octave
    if not grace:
        x += "<duration>%d</duration>" % dur
    if tie in ("start", "both"):
        x += '<tie type="start"/>'
    if tie in ("stop", "both"):
        x += '<tie type="stop"/>'
    x += "<voice>%d</voice>" % voice
    if typ:
        x += "<type>%s</type>" % typ
    if dot:
        x += "<dot/>"
    if accidental:
        x += "<accidental>%s</accidental>" % accidental
    if tuplet:
        x += "<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification>"
    if stem:
        x += "<stem>%s</stem>" % stem
    for level, kind in beams:
        x += '<beam number="%d">%s</beam>' % (level, kind)
    notations = ""
    if tie in ("start", "both"):
        notations += '<tied type="start"/>'
    if tie in ("stop", "both"):
        notations += '<tied type="stop"/>'
    if ornaments:
        notations += "<ornaments>%s</ornaments>" % ornaments
    if technical:
        notations += "<technical>%s</technical>" % technical
    notations += notations_extra
    if notations:
        x += "<notations>%s</notations>" % notations
    if lyric:
        x += '<lyric number="1"><syllabic>single</syllabic><text>%s</text></lyric>' % esc(lyric)
    return x + "</note>"


def tech(string=None, fingering=None, harmonic=False, thumb=False):
    t = ""
    if string is not None:
        t += "<string>%d</string>" % string
    if fingering is not None:
        t += "<fingering>%d</fingering>" % fingering
    if harmonic:
        t += "<harmonic/>"
    if thumb:
        t += "<thumb-position/>"
    return t


def attrs(divisions=None, fifths=None, beats=None, beat_type=None, clef=True, transpose=None, senza=False):
    x = "<attributes>"
    if divisions is not None:
        x += "<divisions>%d</divisions>" % divisions
    if fifths is not None:
        x += "<key><fifths>%d</fifths></key>" % fifths
    if beats is not None:
        x += "<time><beats>%d</beats><beat-type>%d</beat-type></time>" % (beats, beat_type)
    if senza:
        x += "<time><senza-misura/></time>"
    if clef:
        x += "<clef><sign>F</sign><line>4</line></clef>"
    if transpose:
        x += "<transpose><diatonic>%d</diatonic><chromatic>%d</chromatic></transpose>" % transpose
    return x + "</attributes>"


def barline(loc, style=None, repeat=None, ending=None, times=None):
    x = '<barline location="%s">' % loc
    if style:
        x += "<bar-style>%s</bar-style>" % style
    if ending:
        num, typ = ending
        x += '<ending number="%s" type="%s"/>' % (num, typ)
    if repeat:
        x += '<repeat direction="%s"%s/>' % (repeat, (' times="%d"' % times) if times else "")
    return x + "</barline>"


def direction(words=None, bold=False, rehearsal=None, sound=None, segno=False, coda=False):
    x = "<direction placement=\"above\"><direction-type>"
    if words:
        x += '<words%s>%s</words>' % (' font-weight="bold"' if bold else "", esc(words))
    if rehearsal:
        x += "<rehearsal>%s</rehearsal>" % esc(rehearsal)
    if segno:
        x += "<segno/>"
    if coda:
        x += "<coda/>"
    x += "</direction-type>"
    if sound:
        x += "<sound %s/>" % sound
    return x + "</direction>"


def measure(num, body, implicit=False):
    return '<measure number="%s"%s>%s</measure>' % (num, ' implicit="yes"' if implicit else "", body)


def part(pid, measures):
    return '<part id="%s">%s</part>' % (pid, "".join(measures))


def score(title, parts, part_list, identification=""):
    pl = "".join('<score-part id="%s"><part-name>%s</part-name></score-part>' % (i, esc(n)) for i, n in part_list)
    t = "<work><work-title>%s</work-title></work>" % esc(title) if title else ""
    return HEAD + '<score-partwise version="4.0">%s%s<part-list>%s</part-list>%s</score-partwise>\n' % (t, identification, pl, "".join(parts))


def write(name, text):
    with open(os.path.join(HERE, name), "w", encoding="utf-8") as f:
        f.write(text)


# ----- scale helpers -------------------------------------------------------------------------
G_MAJOR = [("G", 0), ("A", 0), ("B", 0), ("C", 0), ("D", 0), ("E", 0), ("F", 1)]  # step, alter


def g_major_scale(start_octave=2, count=15):
    """Return `count` ascending notes of G major from G<start_octave>."""
    out = []
    octave = start_octave
    for i in range(count):
        step, alter = G_MAJOR[i % 7]
        # octave number rolls over at C
        out.append((step, alter, octave))
        nxt = G_MAJOR[(i + 1) % 7][0]
        if nxt == "C":
            octave += 1
    return out


def scale_sequence():
    up = g_major_scale(2, 15)           # G2 .. G4
    down = list(reversed(up[:-1]))      # F#4 .. G2
    up2 = up[1:]                        # A2 .. G4
    seq = up + down + up2 + down        # 15 + 14 + 14 + 14 = 57
    seq += up[:7]                       # G2 .. F#3  (64 notes)
    return seq


def scale_measures(extra_note_in=None, change_note=None):
    seq = scale_sequence()
    # position/fingering marks on the first stretch: G string (3) first position-ish
    marks = {
        0: tech(3, 0),   # G2 open
        1: tech(3, 1),   # A2
        2: tech(3, 2),   # B2
        3: tech(3, 3),   # C3
        4: tech(2, 0),   # D3 open
        5: tech(2, 1),   # E3
        6: tech(2, 3),   # F#3
        7: tech(2, 4),   # G3
        8: tech(1, 0),   # A3 open
    }
    ms = []
    for m in range(16):
        body = ""
        if m == 0:
            body += attrs(2, 1, 4, 4)
        for b in range(4):
            i = m * 4 + b
            step, alter, octave = seq[i]
            if change_note == i:
                step, alter, octave = "D", 0, 4
            body += note(step, octave, 2, alter=alter, technical=marks.get(i))
            if extra_note_in == m + 1 and b == 3:
                body += note("G", 2, 2)
        if m == 15:
            body += barline("right", style="light-heavy")
        ms.append(measure(m + 1, body))
    return ms


def q(step, octave, alter=0, **kw):
    return note(step, octave, 2, alter=alter, **kw)


def four(steps, **kw):
    """Four quarter notes from (step, octave[, alter]) tuples."""
    return "".join(q(s[0], s[1], s[2] if len(s) > 2 else 0) for s in steps)


# ----- fixtures ---------------------------------------------------------------------------------
def gen():
    write("scale_g_major.musicxml", score("G Major Scale", [part("P1", scale_measures())], [("P1", "Cello")]))
    write("bad_measure.musicxml", score("G Major Scale", [part("P1", scale_measures(extra_note_in=5))], [("P1", "Cello")]))
    write("scale_g_major_edited.musicxml", score("G Major Scale", [part("P1", scale_measures(change_note=10))], [("P1", "Cello")]))

    # OMR piece (sources for the .mxl)
    os.makedirs(os.path.join(HERE, "src", "omr_piece", "META-INF"), exist_ok=True)
    ms = []
    pitches = [("D", 3), ("E", 3), ("F", 3, 1), ("G", 3), ("A", 3), ("G", 3), ("F", 3, 1), ("E", 3)]
    for m in range(8):
        body = attrs(2, 2, 4, 4) if m == 0 else ""
        body += four([pitches[(m + k) % 8] for k in range(4)])
        ms.append(measure(m + 1, body))
    fields = [("omr-tool", "Audiveris"), ("omr-tool-version", "5.4.1"), ("reviewed-by", "agent")]
    misc = "".join('<miscellaneous-field name="%s">%s</miscellaneous-field>' % f for f in fields)
    ident = "<identification><miscellaneous>%s</miscellaneous></identification>" % misc
    omr = score("OMR Etude", [part("P1", ms)], [("P1", "Violoncello")], ident)
    with open(os.path.join(HERE, "src", "omr_piece", "score.xml"), "w", encoding="utf-8") as f:
        f.write(omr)
    with open(os.path.join(HERE, "src", "omr_piece", "META-INF", "container.xml"), "w", encoding="utf-8") as f:
        f.write('<?xml version="1.0" encoding="UTF-8"?>\n<container><rootfiles>'
                '<rootfile full-path="score.xml" media-type="application/vnd.recordare.musicxml+xml"/>'
                "</rootfiles></container>\n")

    # repeats_endings: M1 |: M2 | 1. M3 :| 2. M4 | M5 | M6 (D.C. al Fine) ; Fine is on M2.
    seq = [("D", 3), ("E", 3), ("F", 3, 1), ("G", 3)]
    ms = []
    for i in range(6):
        body = ""
        if i == 0:
            body += attrs(2, 2, 4, 4) + barline("left", style="heavy-light", repeat="forward")
        if i == 1:
            body += direction(words="Fine", sound='fine="yes"')
        body += four([seq[(i + k) % 4] for k in range(4)])
        if i == 2:
            body = barline("left", ending=("1", "start")) + body + barline(
                "right", style="light-heavy", repeat="backward", ending=("1", "stop"))
        if i == 3:
            body = barline("left", ending=("2", "start")) + body + barline("right", ending=("2", "stop"))
        if i == 5:
            body = direction(words="D.C. al Fine", sound='dacapo="yes"') + body
        ms.append(measure(i + 1, body))
    write("repeats_endings.musicxml", score("Repeats and Endings", [part("P1", ms)], [("P1", "Cello")]))

    # repeats_jumps: M1 M2(segno) M3(to coda) M4(D.S. al Coda) M5(coda) M6
    ms = []
    for i in range(6):
        body = attrs(2, 2, 4, 4) if i == 0 else ""
        if i == 1:
            body += direction(segno=True, sound='segno="segno"')
        if i == 2:
            body += direction(words="To Coda", sound='tocoda="coda"')
        if i == 3:
            body += direction(words="D.S. al Coda", sound='dalsegno="segno"')
        if i == 4:
            body += direction(coda=True, sound='coda="coda"')
        body += four([seq[(i + k) % 4] for k in range(4)])
        ms.append(measure(i + 1, body))
    write("repeats_jumps.musicxml", score("Segno and Coda", [part("P1", ms)], [("P1", "Cello")]))

    # special_notes: transposed up a major second (diatonic 1, chromatic 2), divisions 2 then 3
    m1 = attrs(2, 1, 4, 4, transpose=(1, 2))
    m1 += note("A", 2, 4, typ="half", tie="start", technical=tech(3, 1))
    m1 += note("A", 2, 2, tie="stop")
    m1 += note("B", 2, 2)
    m2 = note("D", 3, 4, typ="half", technical=tech(2, 0)) + note("A", 3, 4, typ="half", chord=True, technical=tech(1, 0))
    m2 += note("E", 3, 0, typ="eighth", grace=True)
    m2 += note("E", 3, 2) + note("G", 3, 2, rest=True)
    m2 = m2.replace("<note><rest/><duration>2</duration>", "<note><rest/><duration>2</duration>")
    m3 = note("C", 3, 4, typ="half", ornaments="<trill-mark/>") + note("A", 3, 4, typ="half", technical=tech(harmonic=True))
    m4 = attrs(divisions=3, clef=False)
    m4 += note("G", 2, 1, typ="eighth", tuplet=True) + note("A", 2, 1, typ="eighth", tuplet=True) + note("B", 2, 1, typ="eighth", tuplet=True)
    m4 += note("C", 3, 3) + note("D", 3, 3) + note("E", 3, 3)
    write("special_notes.musicxml", score("Special Notes", [part("P1", [measure(1, m1), measure(2, m2), measure(3, m3), measure(4, m4)])], [("P1", "Cello")]))

    # multipart: piano + cello
    pm = [measure(i + 1, (attrs(2, 0, 4, 4, clef=False) if i == 0 else "") + four([("C", 4), ("E", 4), ("G", 4), ("C", 5)])) for i in range(2)]
    cm = [measure(i + 1, (attrs(2, 0, 4, 4) if i == 0 else "") + four([("C", 3), ("D", 3), ("E", 3), ("F", 3)])) for i in range(2)]
    write("multipart.musicxml", score("Multipart", [part("P1", pm), part("P2", cm)], [("P1", "Piano"), ("P2", "Violoncello")]))
    am = [measure(i + 1, (attrs(2, 0, 4, 4) if i == 0 else "") + four([("C", 3), ("D", 3), ("E", 3), ("F", 3)])) for i in range(2)]
    bm = [measure(i + 1, (attrs(2, 0, 4, 4) if i == 0 else "") + four([("C", 4), ("D", 4), ("E", 4), ("F", 4)])) for i in range(2)]
    write("ambiguous_parts.musicxml", score("Ambiguous", [part("P1", am), part("P2", bm)], [("P1", "Part 1"), ("P2", "Part 2")]))

    # sections_marked: 10 measures
    ms = []
    for i in range(10):
        num = i + 1
        body = attrs(2, 0, 4, 4) if i == 0 else ""
        if num == 3:
            body += direction(rehearsal="A")
        if num == 5:
            body += direction(words="Variation I", bold=True)
        body += four([seq[(i + k) % 4] for k in range(4)])
        if num == 6:
            body += barline("right", style="light-light")
        ms.append(measure(num, body))
    write("sections_marked.musicxml", score("Sections", [part("P1", ms)], [("P1", "Cello")]))

    # unfold_broken: a D.S. that names a segno which does not exist
    ms = []
    for i in range(4):
        body = attrs(2, 2, 4, 4) if i == 0 else ""
        if i == 2:
            body += direction(words="D.S.", sound='dalsegno="nowhere"')
        body += four([seq[(i + k) % 4] for k in range(4)])
        ms.append(measure(i + 1, body))
    write("unfold_broken.musicxml", score("Broken Jumps", [part("P1", ms)], [("P1", "Cello")]))

    gen_analysis()
    gen_etude()
    gen_notation()


def gen_analysis():
    """Scores for the analysis tests (User Story 3): double stops, a different piece, a long prelude."""
    # Letter + octave helpers: "F#3" -> ("F", 1, 3).
    def pn(name):
        step = name[0]
        alter = 1 if "#" in name else (-1 if name[1:2] == "b" else 0)
        return step, alter, int(name[-1])

    # Duration in divisions (a quarter is 2) to note type.
    types = {1: "eighth", 2: "quarter", 3: "quarter", 4: "half", 6: "half", 8: "whole"}

    def seq(items):
        """items: ("D3", 2) single notes, or (["D3", "A3"], 4) double stops."""
        out = ""
        for what, dur in items:
            names = what if isinstance(what, list) else [what]
            for k, nm in enumerate(names):
                st, al, oc = pn(nm)
                out += note(st, oc, dur, typ=types[dur], alter=al, chord=(k > 0), dot=dur in (3, 6))
        return out

    def rest_(dur):
        return note("C", 3, dur, typ=types[dur], rest=True, dot=dur in (3, 6))

    ds = [
        [("D3", 2), ("E3", 2), ("F#3", 2), ("G3", 2)],
        [("A3", 2), ("B3", 2), ("C#4", 2), ("D4", 2)],
        [(["D3", "A3"], 4), (["G3", "B3"], 4)],
        [("A3", 2), ("G3", 2), ("F#3", 2), ("E3", 2)],
        [("D3", 2), ("F#3", 2), (["A3", "D4"], 4)],
        [("E3", 2), ("G3", 2), (["B3", "E4"], 2), (["A3", "C#4"], 2)],
        [("D3", 2), ("E3", 2), ("F#3", 2), ("G3", 2)],
        [(["G2", "D3"], 4), (["A2", "E3"], 4)],
        [("B2", 2), ("C#3", 2), ("D3", 2), ("E3", 2)],
        [("F#3", 2), ("G3", 2), ("A3", 2), ("B3", 2)],
        [(["D3", "A3"], 2), ("F#3", 2), (["E3", "B3"], 2), ("A3", 2)],
        [(["D3", "A3"], 8)],
    ]
    ms = []
    for i, items in enumerate(ds):
        body = attrs(2, 2, 4, 4) if i == 0 else ""
        body += seq(items)
        if i == len(ds) - 1:
            body += barline("right", style="light-heavy")
        ms.append(measure(i + 1, body))
    write("double_stops.musicxml", score("Double Stops Study", [part("P1", ms)], [("P1", "Cello")]))

    # other_piece: leaps and dotted rhythms in the same range as the others.
    op = [
        [("E2", 2), ("B2", 2), ("G3", 2)],
        [("F#3", 3), ("B3", 1), ("A3", 1), ("F#3", 1)],
        [("G3", 4), ("E3", 2)],
        [("C4", 2), ("A3", 2), ("E3", 2)],
        [("D3", 3), ("F#3", 1), ("A3", 2)],
        [("B3", 6)],
        [("E4", 2), ("D4", 1), ("C4", 1), ("B3", 2)],
        [("G3", 2), ("E3", 2), ("B2", 2)],
        [("C3", 3), ("D3", 1), ("E3", 2)],
        [("A3", 4), ("F#3", 2)],
        [("B2", 1), ("D3", 1), ("F#3", 1), ("A3", 1), ("D4", 2)],
        [("E3", 6)],
    ]
    ms = []
    for i, items in enumerate(op):
        body = attrs(2, 1, 3, 4) if i == 0 else ""
        body += seq(items)
        if i == len(op) - 1:
            body += barline("right", style="light-heavy")
        ms.append(measure(i + 1, body))
    write("other_piece.musicxml", score("Wandering Song", [part("P1", ms)], [("P1", "Cello")]))

    # suite_prelude: in the style of a cello-suite prelude, one broken-chord figure per measure.
    g_scale = []
    octave = 2
    for i in range(7 * 3):
        step, alter = G_MAJOR[i % 7]
        g_scale.append((step, alter, octave))
        if G_MAJOR[(i + 1) % 7][0] == "C":
            octave += 1
    degrees = [0, 3, 4, 0, 5, 1, 4, 2] * 5   # 40 measures
    figure = [0, 4, 9, 8, 9, 4, 9, 4]          # root, fifth, third (octave up), second, ...
    ms = []
    for i, d in enumerate(degrees):
        body = attrs(4, 1, 4, 4) if i == 0 else ""
        for _ in range(2):
            for f in figure:
                st, al, oc = g_scale[d + f]
                body += note(st, oc, 1, typ="16th", alter=al)
        if i == len(degrees) - 1:
            body += barline("right", style="light-heavy")
        ms.append(measure(i + 1, body))
    write("suite_prelude.musicxml", score("Suite Prelude", [part("P1", ms)], [("P1", "Violoncello")]))


def gen_etude():
    """etude_marked.musicxml for the report tests (User Story 4): 12 bars of 4/4 in D major, three
    sections (rehearsal marks A, B, C), string and fingering marked on part of the notes (two notes
    have a string but no fingering), C#4 ten times: eight on the A string right after a shift (a
    different closed-hand position than the last marked note) and two unmarked. Subdivisions: beat, 1/2 (offbeat eighths), 1/4 and 3/4
    (sixteenths, dotted rhythm), 1/3 and 2/3 (eighth triplets). divisions = 12 (a quarter)."""
    def pn(name):
        step = name[0]
        alter = 1 if "#" in name else 0
        return step, alter, int(name[-1])

    Q, E, S, T, H, W, DE = 12, 6, 3, 4, 24, 48, 9       # quarter, eighth, 16th, triplet eighth, half, whole, dotted eighth
    kinds = {Q: "quarter", E: "eighth", S: "16th", T: "eighth", H: "half", W: "whole", DE: "eighth"}

    def n(name, dur, mark=None):
        """One note: pitch name, duration in divisions, optional (string, finger)."""
        step, alter, octave = pn(name)
        return note(step, octave, dur, typ=kinds[dur], alter=alter, dot=(dur == DE), tuplet=(dur == T),
                    technical=tech(*mark) if mark else None)

    # Marks: A string = 1, D string = 2. (string, finger)
    a0, b1, c1, d1 = (1, 0), (1, 1), (1, 1), (1, 1)   # A3 open; B3, C#4, D4 with finger 1
    d_open, e1, f3, g4 = (2, 0), (2, 1), (2, 3), (2, 4)

    bars = [
        # Section A (bars 1-4): beats and offbeat eighths.
        [n("A3", Q, a0), n("B3", Q, b1), n("C#4", Q, c1), n("B3", Q, b1)],
        [n("D3", E, d_open), n("E3", E, e1), n("F#3", E, f3), n("G3", E, g4),
         n("A3", E), n("G3", E), n("F#3", E), n("E3", E)],
        [n("B3", Q, b1), n("C#4", E, c1), n("B3", E, b1), n("A3", Q, a0), n("B3", E, b1), n("C#4", E, c1)],
        [n("D4", H, d1), n("C#4", Q), n("B3", Q, (1, None))],
        # Section B (bars 5-8): sixteenths (1/4, 3/4), dotted eighths.
        [n("D3", S), n("E3", S), n("F#3", S), n("E3", S), n("F#3", S), n("G3", S), n("A3", S), n("G3", S),
         n("A3", S, a0), n("B3", S, b1), n("C#4", S, c1), n("B3", S, b1), n("A3", S, a0), n("G3", S), n("F#3", S), n("E3", S)],
        [n("F#3", DE, f3), n("G3", S, g4), n("A3", DE, a0), n("G3", S), n("F#3", DE), n("E3", S, e1), n("D3", DE, d_open), n("E3", S)],
        [n("F#3", E), n("G3", S), n("A3", S), n("B3", E, b1), n("C#4", S, c1), n("D4", S, d1),
         n("C#4", E, c1), n("B3", S, b1), n("A3", S, a0), n("G3", Q)],
        [n("F#3", H, f3), n("E3", Q, e1), n("D3", Q, d_open)],
        # Section C (bars 9-12): eighth triplets (1/3, 2/3), quarters, halves.
        [n("D4", T, d1), n("C#4", T), n("B3", T, b1), n("A3", T, a0), n("B3", T, b1), n("C#4", T, c1),
         n("D4", T, d1), n("B3", T), n("A3", T), n("G3", T), n("A3", T, a0), n("B3", T, b1)],
        [n("C#4", Q, c1), n("B3", T, b1), n("A3", T), n("G3", T), n("F#3", Q, f3), n("G3", T), n("A3", T), n("B3", T, b1)],
        [n("A3", H, a0), n("F#3", Q, f3), n("G3", Q, g4)],
        [n("D3", W, (2, None))],
    ]
    ms = []
    for i, notes in enumerate(bars):
        body = ""
        if i == 0:
            body += attrs(12, 2, 4, 4)
        if i in (0, 4, 8):
            body += direction(rehearsal="ABC"[i // 4])
        body += "".join(notes)
        if i == len(bars) - 1:
            body += barline("right", style="light-heavy")
        ms.append(measure(i + 1, body))
    write("etude_marked.musicxml", score("Etude in D", [part("P1", ms)], [("P1", "Cello")]))


def gen_notation():
    """notation_elements: one of each written element, and markings the notation must ignore.

    Divisions are 12, so a sixteenth is 3, a triplet eighth 4 and a quarter 12.
    """
    def nattrs(divisions=None, key=None, mode=None, time=None, clef=None):
        x = "<attributes>"
        if divisions is not None:
            x += "<divisions>%d</divisions>" % divisions
        if key is not None:
            x += "<key><fifths>%d</fifths>%s</key>" % (key, "<mode>%s</mode>" % mode if mode else "")
        if time is not None:
            x += "<time><beats>%d</beats><beat-type>%d</beat-type></time>" % time
        if clef is not None:
            sign, line, octave_change = clef
            x += "<clef><sign>%s</sign><line>%d</line>%s</clef>" % (
                sign, line, "<clef-octave-change>%d</clef-octave-change>" % octave_change if octave_change else "")
        return x + "</attributes>"

    def dynamics(mark):
        return '<direction placement="below"><direction-type><dynamics><%s/></dynamics></direction-type></direction>' % mark

    slur = lambda t: '<slur type="%s" number="1"/>' % t
    staccato = "<articulations><staccato/></articulations>"

    # Measure 1: bass clef, D major, 4/4. Four sixteenths, a dotted eighth with a sixteenth that
    # has a backward hook, an eighth triplet, an eighth rest and an eighth. Dynamics, a text
    # direction, a slur, a staccato and a lyric are there to be ignored.
    m1 = nattrs(12, 2, "major", (4, 4), ("F", 4, 0)) + direction(words="dolce") + dynamics("p")
    m1 += note("D", 3, 3, typ="16th", stem="down", beams=[(1, "begin"), (2, "begin")], notations_extra=slur("start"))
    m1 += note("E", 3, 3, typ="16th", stem="down", beams=[(1, "continue"), (2, "continue")], notations_extra=staccato)
    m1 += note("F", 3, 3, typ="16th", alter=1, stem="down", beams=[(1, "continue"), (2, "continue")])
    m1 += note("G", 3, 3, typ="16th", stem="down", beams=[(1, "end"), (2, "end")])
    m1 += note("A", 3, 9, typ="eighth", dot=True, stem="up", beams=[(1, "begin")], notations_extra=slur("stop"))
    m1 += note("G", 3, 3, typ="16th", stem="up", beams=[(1, "end"), (2, "backward hook")])
    m1 += note("B", 2, 4, typ="eighth", tuplet=True, stem="up", beams=[(1, "begin")],
               notations_extra='<tuplet type="start" bracket="yes" number="1"/>')
    m1 += note("C", 3, 4, typ="eighth", alter=1, tuplet=True, stem="up", beams=[(1, "continue")])
    m1 += note("D", 3, 4, typ="eighth", tuplet=True, stem="up", beams=[(1, "end")],
               notations_extra='<tuplet type="stop" number="1"/>')
    m1 += note("C", 3, 6, typ="eighth", rest=True)
    m1 += note("G", 3, 6, typ="eighth", stem="up", lyric="la")

    # Measure 2: an unprinted and a printed accidental, a tenor clef inside the measure, a grace
    # note and a two-note chord.
    m2 = note("F", 3, 12, alter=1, stem="down")
    m2 += note("F", 3, 12, stem="down", accidental="natural")
    m2 += nattrs(clef=("C", 4, 0)) + direction(words="poco rit.") + dynamics("f")
    m2 += note("A", 3, 0, typ="eighth", grace=True, slash=True, stem="up")
    m2 += note("G", 3, 24, typ="half", alter=1, stem="up", accidental="sharp")
    m2 += note("B", 3, 24, typ="half", chord=True, stem="up")

    # Measure 3: key and time change at the measure start (no mode given) and a whole-measure rest.
    m3 = nattrs(key=-1, time=(3, 4)) + note("C", 3, 36, typ=None, rest=True, rest_measure=True)

    # Measure 4: two voices, so that voice 2 is written after voice 1 but starts with it.
    m4 = note("G", 2, 12, stem="up") + note("A", 2, 12, stem="up") + note("B", 2, 12, stem="up")
    m4 += "<backup><duration>36</duration></backup>"
    m4 += note("C", 2, 36, typ="half", dot=True, voice=2, stem="down")

    # Measure 5: treble clef an octave down, a sixteenth with a forward hook, then a half note.
    m5 = nattrs(clef=("G", 2, -1))
    m5 += note("E", 3, 3, typ="16th", stem="up", beams=[(1, "begin"), (2, "forward hook")])
    m5 += note("F", 3, 9, typ="eighth", dot=True, stem="up", beams=[(1, "end")])
    m5 += note("G", 3, 24, typ="half", stem="down")
    m5 += barline("right", style="light-heavy")

    ms = [measure(i + 1, m) for i, m in enumerate([m1, m2, m3, m4, m5])]
    write("notation_elements.musicxml", score("Notation Elements", [part("P1", ms)], [("P1", "Cello")]))


if __name__ == "__main__":
    gen()
