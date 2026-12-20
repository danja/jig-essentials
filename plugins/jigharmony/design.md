# JigHarmony: Harmonizer

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Adds up to four harmony voices to a single melody line: a voice, a lead instrument. Voices can
sit at fixed intervals, follow a key and scale so the harmony stays in key, or play the notes
you hold on a MIDI keyboard.

## Quick start

1. Set **Key** and **Scale** to those of the song.
2. Set **Voice 1 interval** to a third above (+3 scale degrees, in Diatonic mode).
3. Set its **Level** and **Pan**, and add more voices as needed.
4. To play the harmonies yourself, set **Mode** to MIDI and hold notes on a keyboard.

## Controls

Global:

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Fixed, Diatonic, MIDI | Diatonic | How the voices choose their pitch |
| Key | `key` | C to B | C | Diatonic mode |
| Scale | `scale` | Major, Minor, Dorian, Mixolydian, Harmonic minor, Pentatonic | Major | Diatonic mode |
| Formants | `formants` | Off, On | On | Keeps each voice sounding like the source |
| Humanise | `humanise` | 0 to 100% | 20% | Small random pitch and timing differences between voices |
| Dry level | `dry_level` | −60 to 0 dB | 0 dB | The original voice |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

Per voice, `v1_` to `v4_`:

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| On | `v<n>_on` | Off, On | Voice 1 on | |
| Interval | `v<n>_interval` | −24 to +24 | +3, −3, +5, +7 | Semitones (Fixed) or scale degrees (Diatonic) |
| Level | `v<n>_level` | −60 to +6 dB | −6 dB | |
| Pan | `v<n>_pan` | −100 to +100% | −50, +50, −25, +25 | |
| Delay | `v<n>_delay` | 0 to 100 ms | 0 ms | Offsets the voice in time, for a looser double |

## Inputs, outputs and latency

- Stereo in (summed to mono for detection), stereo out, and MIDI in for MIDI mode.
- Latency equals JigPitch's Quality mode and is reported. The dry voice is aligned.

## How it works

```
in → mono sum → pitch detector → per voice: target pitch (fixed, diatonic snap, or held note)
   → JigPitch engine → level, pan, delay → sum with aligned dry → output → out L/R
```

## Editor

None at first: the generated panel. Later, a keyboard showing the detected note and each
voice's note.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| JigPitch's engine | `shift`, `pitch` | to write (JigPitch first) |
| Key and scale model | `scale` | to write; shared with JigTune and the generators |
| MIDI note state | `midi` | to write |
| Seeded PRNG (humanise) | `random` | to write |
| Band stage (`v<n>_` runs) | `stage` | to write (generalise JigEQ's bands) |
| Output | `stage` | exists |

### Tests and specifications

- With all voices off, the output is the input delayed by the latency.
- Diatonic +3 in C major: E for an input C, F for an input D, and G for an input E, each
  within 2 cents.
- In MIDI mode, a held note sets each active voice's pitch within 2 cents.
- Humanise 0 is deterministic. Any humanise is deterministic for a given seed.

### Reference

None in downspout. It builds on JigPitch.
