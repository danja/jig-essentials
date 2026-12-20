# JigTune: Pitch Correction

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Tunes a single voice or instrument to the nearest note of a key and scale, or to the notes
you hold on a keyboard. It ranges from transparent correction to the hard-tuned effect. The
pitch it detects can also be sent out as MIDI, to drive other plugins.

## Quick start

1. Set **Key** and **Scale** to those of the song.
2. For natural correction, set **Speed** to 50 to 100 ms and **Humanise** to 30%.
3. For the hard-tuned effect, set Speed to 0.
4. To force specific notes, set **Target** to MIDI and hold them on a keyboard.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Target | `target` | Scale, MIDI | Scale | Where notes are pulled to |
| Key | `key` | C to B | C | |
| Scale | `scale` | Chromatic, Major, Minor, Dorian, Mixolydian, Harmonic minor, Pentatonic, Blues | Major | |
| Speed | `speed` | 0 to 400 ms | 40 ms | How fast a note is pulled to pitch. 0 is instant |
| Humanise | `humanise` | 0 to 100% | 0% | Lets sustained notes keep some of their natural movement |
| Amount | `amount` | 0 to 100% | 100% | How far towards the target each note is pulled |
| Formants | `formants` | Off, On | On | |
| Tracking | `tracking` | Low voice, High voice, Instrument | High voice | Sets the detector's range |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in (detected from the mono sum, and both channels corrected the same), stereo out.
- MIDI in for the MIDI target. MIDI out carries the detected note: a note-on when a voiced note starts or changes, and a note-off when it ends.
- Latency equals JigPitch's Live mode, about 10 ms, and is reported.

## How it works

```
in → mono sum → pitch detector → voiced? → nearest target note → glide (Speed, Humanise)
   → shift ratio → JigPitch engine (Live) → mix → output → out L/R
```

Unvoiced sound (breaths, consonants) passes through unshifted.

## Editor

A scrolling trace of the detected pitch and the corrected pitch over a note grid, with text
for the current note and its offset in cents.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Pitch detector, PSOLA shifter | `pitch`, `shift` | to write (JigPitch first) |
| Key and scale model | `scale` | to write |
| MIDI state | `midi` | to write |
| Mix, Output | `stage` | exist |

### Tests and specifications

- At Amount 0 the output is the input delayed by the latency.
- A sung note 40 cents flat, at Speed 0, comes out within 3 cents of the target.
- Speed T: correction reaches 63% at T, ±10%.
- A sine glide across a semitone in Chromatic at Speed 0 comes out as stepped notes.
- Unvoiced noise passes unshifted.

### Reference

`~/github/downspout/plugins/qune`: its three quality tiers, formant handling and pitch trace.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- MIDI out from an effect is allowed by the format: a plugin that produces MIDI as well as audio must declare `trn:requires jig:MidiOut` (`vocabs/shapes.ttl`). Building JigTune adds a `midiOut: true` option to `bin/generate.js` for effects. It sends a note-on when a voiced note starts or changes, and a note-off when it ends.
