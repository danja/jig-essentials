# JigHarmony: Harmonizer

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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
| Dry level | `dry_level` | −60 to 0 dB | 0 dB | The original voice, aligned. Off at −60 |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

Per voice, `v1_` to `v4_`:

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| On | `v<n>_on` | Off, On | Voice 1 on | |
| Interval | `v<n>_interval` | −24 to +24 | +3, −3, +5, +7 | Semitones (Fixed), or a musical interval (Diatonic): 3 is a third above, −3 a third below, 1 the same note |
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

A five-octave keyboard with H on the note heard and 1 to 4 on the note each voice sings, and the
same as text, with cents. A voice that is not singing says why: it is off, its level is off, it is
waiting for a note, or no key is held for it. The voices' notes leave out Humanise's drift. The
last note heard stays shown through a breath, as the voices hold it too.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| JigPitch's engine | `shift::PhaseVocoder`, `pitch::Yin` | exists |
| Key and scale model | `scale` | exists; shared with JigTune and the generators |
| MIDI note state | in the plugin | a held-note table; a shared block waits for a second user |
| Seeded PRNG (humanise) | in the plugin | splitmix64 |
| Per-voice port group (`v<n>_`) | `plugin.js` | a function in plugin.js makes the four sets; no Rust stage needed |
| Output | `stage` | exists |

### Tests and specifications

- With all voices off, the output is the input delayed by the latency, bit for bit.
- Diatonic +3 in C major: E for an input C, F for an input D, and G for an input E, each
  within 12 cents (the shifter's accuracy; the scale arithmetic is exact in the crate's tests).
- A voice keeps the singer's deviation: D 30 cents sharp gives F 30 cents sharp.
- In MIDI mode, a held note sets the voice's pitch within 12 cents, and releasing it silences the voice.
- Humanise 0 is deterministic. Any humanise is deterministic: the seed is fixed.
- Pan, level and a voice's delay do what they say; noise, NaN and a four-voice chord of noise stay finite.

### Reference

None in downspout. It builds on JigPitch.
- The Interval counts as a musical interval in Diatonic mode: 1 is a unison, 3 a third, −3 a
  third below (0 and ±1 are unison). The design said "+3 scale degrees"; that meant this.
- The voice's shift is an integer number of semitones from the scale note nearest the singer's
  pitch, so the singer's vibrato and scoops come along instead of being corrected.
- MIDI mode gives the k-th voice that is on the k-th lowest held note; voices with no note are
  silent. The voice follows the note exactly, in tune with it.
- Pitch is from YIN at about 12 kHz (jig-dsp `pitch`): clear above clarity 0.85, and a sound
  that is not clear keeps the last pitch, so a breath does not drop the harmony mid-phrase.
- The pan law is constant power with the centre at −3 dB.
- Humanise: each voice drifts by up to ±25 cents at 100%, a new random target every 150 ms,
  and gets its own fixed extra delay of up to 15 ms.
