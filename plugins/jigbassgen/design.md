# JigBassGen: Bassline Generator

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Writes basslines as MIDI that follow a chord progression and lock to the beat. The chords
come from MIDI in (from JigChordGen, or played) or from a key. Choose a style, from root notes
to walking lines to acid sequences, for any bass instrument.

## Quick start

1. Route its MIDI output to a bass instrument (JigSynth, JigGM).
2. Either send it chords on its MIDI input, or set **Key** and **Scale** and let it follow
   a four-chord progression of the key (I, vi, IV, V, one chord to the bar).
3. Choose a **Style** and **Density**.
4. Press **Reroll** for a different line.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Style | `style` | Root, Octaves, Walking, Funk, Acid, Arpeggio | Root | |
| Harmony from | `harmony` | MIDI in, Key | MIDI in | MIDI in: the chord held (its lowest key is the root, its other pitch classes the tones). With none held it plays the key's progression, as Key always does |
| Key | `key` | C to B | C | When Harmony is Key, or no chord is held |
| Scale | `scale` | Major, Minor, Dorian, Mixolydian, Pentatonic, Blues | Minor | |
| Density | `density` | 0 to 100% | 50% | |
| Octave | `octave` | 0 to 3 | 1 (C1 to C2) | The octave the roots are in: a root is the note of its pitch class in that octave. Octave and approach notes go above and below it |
| Gate | `gate` | 10 to 100% | 80% | Note length as a share of the step |
| Swing | `swing` | 0 to 75% | 0% | |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | A new line. The project saves how many times it was pressed |
| Channel | `channel` | 1 to 16 | 2 | |

## Inputs, outputs and latency

- MIDI in (chords) and out. Uses the host transport (required). Nothing but note on and off and all-notes-off is read from MIDI in, and nothing is passed through.
- It has no audio, so `tests/generators.test.js` plays it, with a held chord.

## How it works

```
chord (held notes, or the key's progression) → root and chord tones
transport → steps → style's rhythm → pitch choice (root, fifth, octave, passing tones, seeded)
          → gate, swing → note-on and note-off at their frames
```

## Editor

None at first: the generated panel. Later, a piano roll of the current bar.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock, seeded PRNG | `clock`, `random` | exist (JigBeatGen made them) |
| Key and scale model, chord recognition from held notes | `scale`, `chord` | exist: `chord::Chord` is the lowest held key with its pitch classes, or three alternate notes of the scale on a degree |
| MIDI state (held notes) | in the plugin | a 128-bit set |

### Tests and specifications

- Deterministic for the same seed, chords and transport, in blocks of 1, 37, 100 and 128 for every style, and bar 4 played through is bar 4 jumped to. Another seed is another Acid line; the same seed the same.
- Every note is in the current chord or scale for all six styles and all six scales in the key of G (a scale step from the root is on the scale even where the root is not); Root style is always the root, and over the key's progression in C minor it is C, A♭, F, G in turn. Notes sit in the chosen octave (24 to 35 by default, 48 to 59 for Octave 3), and the Key moves them. Over a held E major chord, Arpeggio plays only E, G♯ and B.
- With chords arriving on MIDI in, a chord change at beat b changes the line from the next step after b: a G chord sent in the middle of bar two is heard from the next step, and what came before is C. Harmony from Key ignores what is held.
- Styles: Octaves is eighths alternating the root and its octave (24, 36, 24, 36 …); Arpeggio over C-E-G is 24, 28, 31, 36; Walking at 50% has its four quarters in each bar and starts on the root, and its fourth beat is a scale step below the root of the next bar (for four keys and scales and three seeds over the key's progression; in C major, G before A minor), or of the held chord when the chord comes from MIDI in; Gate 50% ends a note 3000 frames after it starts; Density 0 is silent and more density is more notes.
- Every note-on has a note-off, with no note on twice, for every style, and stopping the transport sends note-offs for anything held. Reroll changes the line, and the count survives `save_state`; the channel is the port's.

### Reference

`bassgen` and `ground` in Jiggy.
- Built as planned, with these choices. Each style is a table of sixteen steps (how likely, whether accented) and a rule for what the note is. A note plays if a number from a hash of (seed, bar, step) is below min(1, 2 × weight × Density), so the core notes (weight 1) always play from 50% and nothing depends on what played before.
- The key's progression is I, vi, IV, V by scale degree (taken modulo the scale's length, so the pentatonic and blues scales get their own), one chord to the bar, and its chords are the root, third and fifth of the scale on that degree.
- Roles: Root, Octave (+12), Third and Fifth (of the held chord, or of the scale chord), Chord (a random tone), Up and Down (scale steps from the root), Approach (the scale step below the root the next bar starts on, in the octave the roots sit in, so it leads straight into it) and Any (a few useful steps). Walking's approach note is a scale step, not a chromatic one, so every note stays in the scale.
- Acid slides: 30% of its notes run 10% into the next, which then ends them as the next note-on, so a synth with glide sounds them tied.
- The walking line's approach looks ahead one bar (added 2026-12-22). Over the key's progression the next chord is known, so it leads into the next root. With Harmony from MIDI in, the next chord has not been played yet, so it leads into the held chord's own root, as before.
- Not built: the piano-roll editor, and swing beyond the sixteenth grid.
