# JigTune: Pitch Correction

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

Tunes a single voice or instrument to the nearest note of a key and scale, or to the notes
you hold on a keyboard. It ranges from transparent correction to the hard-tuned effect. The
pitch it detects can also be sent out as MIDI, to drive other plugins.

## Quick start

1. Set **Key** and **Scale** to those of the song.
2. For natural correction, set **Speed** to 50 to 100 ms and **Humanise** to 30%.
3. For the hard-tuned effect, set Speed to 0.
4. To force specific notes, set **Target** to MIDI and hold them on a keyboard.
5. For larger corrections, choose **Preserve** before playback to keep vocal resonances in place.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Target | `target` | Scale, MIDI | Scale | Where notes are pulled to |
| Key | `key` | C to B | C | |
| Scale | `scale` | Chromatic, Major, Minor, Dorian, Mixolydian, Harmonic minor, Pentatonic, Blues | Major | |
| Speed | `speed` | 0 to 400 ms | 40 ms | How fast a note is pulled to pitch. 0 is instant |
| Humanise | `humanise` | 0 to 100% | 0% | Lets a held note keep its natural movement (vibrato) while its centre is pulled to pitch |
| Amount | `amount` | 0 to 100% | 100% | How far towards the target each note is pulled |
| Tracking | `tracking` | Low voice, High voice, Instrument | High voice | Sets the detector's range |
| Formants | `formants` | Live, Preserve | Live | Use a short delay or preserve the spectral envelope |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in (detected from the mono sum, and both channels corrected the same), stereo out.
- MIDI in for the MIDI target. MIDI out carries the detected note: a note-on when a voiced note starts or changes, and a note-off when it ends.
- Live has 10 ms latency (480 frames at 48 kHz). Preserve has 2047 frames. Both report latency. Switching engines briefly blends their outputs.

## How it works

```
in → mono sum → pitch detector → voiced? → nearest target note → glide (Speed, Humanise)
   → shift ratio → LiveShifter or phase vocoder → mix → output → out L/R
```

Unvoiced sound (breaths, consonants) passes through unshifted.

## Editor

A trace of the last ten seconds over a grid of fourteen semitones: a thin line for the pitch
heard and a thick one for where it is moved to. The line breaks where no pitch is clear, the grid
moves when the voice leaves it, and the rows of the chosen scale are lighter (not with Target on
MIDI, which has no scale). Below it, as text: the note heard with its Hz and cents, the note it is
pulled to, and the correction in cents. Under reduced motion the trace does not scroll: two level
lines show the newest pitches.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Phase vocoder with spectral envelope | `shift::PhaseVocoder` | Shared with JigPitch |
| Pitch detector, delay-line shifter | `pitch::Yin`, `shift::LiveShifter` | exist; the shifter gained `set_window` |
| Key and scale model | `scale` | exists; gained Chromatic and Blues |
| MIDI state | in the plugin | a held-note table, and MIDI out through `Io.midi.send` |
| Mix, Output | `stage` | exist |

### Tests and specifications

- At Amount 0 the output is the input delayed by the latency.
- A sine 40 cents flat or 35 cents sharp of A, at Speed 0 in Chromatic, comes out within 3 cents of A. In C major, 70.2 (a little sharp of A♯, not in the scale) goes to B within 4 cents. A held MIDI note is the target within 4 cents, and with none held nothing is pulled.
- Speed T: correction reaches about 63% at T (between 52% and 75% in the test, which also counts the detector's own lag).
- With Preserve, shifting D3 to D4 keeps the strongest resonance near the original eighth harmonic.
- In Live mode with Amount 0, or with sound that has no pitch, the output is the input delayed by 480 frames, bit for bit. Mix 0 is the aligned original.
- A glide up a semitone in Chromatic at Speed 0 stays on A at the start and on A♯ at the end, within 5 cents each.
- MIDI out: one note-on (A3) for a steady sine; a note-off and a note-on when it moves to A♯; a note-off 50 ms after it stops; nothing for noise.
- Unvoiced noise passes unshifted (above).

### Reference

`~/github/downspout/plugins/qune`: its three quality tiers, formant handling and pitch trace.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- MIDI out from an effect is allowed by the format: a plugin that produces MIDI as well as audio must declare `trn:requires jig:MidiOut` (`vocabs/shapes.ttl`). Building JigTune adds a `midiOut: true` option to `bin/generate.js` for effects. It sends a note-on when a voiced note starts or changes, and a note-off when it ends.
- Preserve uses JigPitch's phase vocoder to shift the harmonics while retaining the
  cepstral envelope. Each engine has a matching dry line. Switching to Preserve while
  running lets the vocoder fill before a 5 ms crossfade.
- In Live mode shifting is pitch-synchronous in the sense that matters: the window is set to twice a whole
  number of the voice's periods, so the delay line's two taps are in step and do not comb. The
  window may change by 0.005 samples per sample, so a fast vibrato shifts the window a little
  behind the voice. The latency is therefore 480 frames to within about 1 ms while a voice is
  corrected; it is exact at Amount 0 and for unpitched sound.
- Humanise blends the pitch that is corrected from the instant pitch (0%) to its average over
  about 150 ms (100%): with the average, vibrato is left in and the centre is pulled to the note.
- The MIDI note is the nearest semitone to the pitch heard, velocity 100. It changes when the
  pitch is 0.65 of a semitone from the sounding note.
- Tracking sets the range of pitches it accepts: Low voice 60–350 Hz, High voice 100–1100 Hz,
  Instrument 47–2000 Hz.
- JigTune is the first plugin with MIDI out as an effect: `midiOut: true` in plugin.js adds
  `jig:MidiOut` to the profile and produces Audio and MIDI (bin/generate.js).
