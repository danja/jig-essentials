# JigKeys: Organ and Electric Piano

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Two classic keyboards in one. One is a tonewheel organ with drawbars, percussion, scanner
vibrato and chorus, key click, overdrive and a rotary speaker. The other is a set of
electric pianos: tine, reed and a soft felt piano. Choose **Instrument**, then shape it.

## Quick start

1. Choose **Instrument**: Organ, Tine piano, Reed piano or Felt.
2. Organ: pull the **drawbars** (888000000 is the classic full sound). Add **Percussion**
   for a bright attack, and set the **Rotary** to Slow or Fast.
3. Pianos: set **Tone** for how bright the tines or reeds are, and add **Tremolo**.
4. Use **Drive** for the growl of an overdriven amp.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Instrument | `instrument` | Organ, Tine piano, Reed piano, Felt | Organ | |
| Drawbars 16' to 1' | `bar_16`, `bar_5`, `bar_8`, `bar_4`, `bar_3`, `bar_2`, `bar_1_6`, `bar_1_3`, `bar_1` | 0 to 8 | 8 8 8 0 0 0 0 0 0 | Organ |
| Percussion | `percussion` | Off, 2nd, 3rd | Off | Organ: on the first note of a legato run |
| Percussion decay | `perc_decay` | Fast, Slow | Fast | |
| Vibrato | `vibrato` | Off, V1, V2, V3, C1, C2, C3 | C3 | Organ: scanner vibrato (V) or chorus (C) |
| Key click | `click` | 0 to 100% | 30% | Organ |
| Tone | `tone` | 0 to 100% | 50% | Pianos: hammer hardness and pickup brightness |
| Tremolo | `tremolo` | 0 to 100% | 0% | Pianos |
| Tremolo rate | `tremolo_rate` | 1 to 10 Hz | 5 Hz | |
| Drive | `drive` | 0 to 24 dB | 0 dB | Amp overdrive (shared Saturation stage) |
| Rotary | `rotary` | Off, Slow, Fast | Off | Horn and drum, with their own inertia |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

The mod wheel switches the rotary between Slow and Fast, and the sustain pedal works on the
pianos.

## Inputs, outputs and latency

- MIDI in, stereo out. Uses the transport only if a synced rotary is added later. No latency.

## How it works

```
Organ: 91 tonewheels (always turning) → drawbar busses per key → percussion → scanner vibrato
Pianos: per-voice tine/reed model (modal pair + pickup nonlinearity)
     → drive (oversampled) → rotary (crossover, horn and drum with Doppler and amplitude) → output
```

## Editor

The host's generated panel for now: the nine drawbars are nine sliders in console order (the 8 positions are 3 dB steps, shown as numbers). Drawbars drawn as drawbars, and a rotary speed indicator (the horn and drum speeds are readings), are not built.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Tonewheel bank (sine table, fixed wheels) | in the plugin | 128 always-turning phases, one for each equal-tempered note, a 2048-point table (built in `init`, linear interpolation, −118 dB) |
| Scanner vibrato | `delay::FractionalDelay` | exists: one swinging delay at 6.9 Hz, not a nine-stage chain |
| Modal pair for tines and reeds | `modal::Modal<4>` | exists: four modes each |
| Rotary (LR4 crossover, modulated delays) | `rotary.rs` in the plugin | uses `Crossover` and `FractionalDelay`; becomes a shared block if a second plugin wants it |
| Saturation stage | `shaper::Clipper` | exists: the soft ADAA clipper, as JigDistort's |
| Voice allocator, MIDI | `voice::{Voices, Midi}` | exists |
| Output | `stage` | exists |

### Tests and specifications

- Organ: a key with only the 8' drawbar at 8 is a sine at the key's pitch within 1 cent at six notes from 36 to 96, level 0.047 (both sides together). Each drawbar is its own harmonic in tonewheel tuning (16' is −12 semitones, 5 1/3' is +7, and so on to 1' at +36), within 1 cent.
- Each drawbar step is 3 dB, ±0.3 dB, for all eight steps; position 0 is silent.
- Percussion fires on the first key of a legato run and not on the next (the percussion's 2nd harmonic is over 5 times louder at a fresh run); fast and slow decays differ by over 4 times at 0.3 s. Key click adds over 5 times the attack's high-frequency energy.
- Rotary Fast: horn rotation 6.7 Hz ±0.2 and drum 5.8 Hz ±0.2 after the speed-up (15 s); the horn is ahead of the drum on the way; the mod wheel makes Fast slow; and the envelope of a high note is modulated at 6.7 Hz (that line is over 3 times those at 3 and 10 Hz).
- All three pianos: note 69 is 440 Hz ±2 cents, and velocity changes brightness (over 1.3 times) as well as level; Tone brightens; the pedal holds a felt note over 20 times as loud as the damper does; the tremolo makes the envelope dip at its rate; vibrato and chorus move the 440 Hz line and differ from each other, with V1 shallower than V3.
- Everything stays finite and under 1 with Drive at 24 dB, the rotary fast, the chorus on, and 20 notes held; every voice is free 12 s after its release.

### Reference

- `~/github/downspout/plugins/wheelhouse`, a tonewheel organ.
- `~/github/downspout/plugins/whirligig`, a rotary speaker.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- One plugin, as `docs/plugins.md` lists it. Controls for one instrument family begin their comment with it ("Organ: ...", "Pianos: ..."), following the collection's convention for mode-specific ports (`docs/common-ui.md` section 3). Splitting into an organ and an electric piano stays an option if the panel proves confusing.

### Decisions (2026-12-20)

- The organ's tonewheels are 128 phases that never stop, one for each equal-tempered note; a key reads nine of them, at the drawbars' footages in semitones (−12, 7, 0, 12, 19, 24, 28, 31 and 36). The 5 1/3', 2 2/3', 1 3/5' and 1 1/3' are therefore the equal-tempered fifth, and so on, as on the real instrument (a fifth 2 cents flat, a third 14 cents sharp). A harmonic above 8 kHz folds down an octave, as on the real instrument's top wheels. The wheels start in spread, fixed phases so every render is the same.
- A key has a 3 ms attack and a 15 ms release, so it does not click by itself; the click is a separate burst of differenced noise, scaled by Key click, which fades by 0.5% a sample.
- Drawbars are eight 3 dB steps (position 8 is 0 dB). The level of a key is 0.047 of the sum, so 888000000 reaches about 0.14. The whole instrument is 6.5 dB down, so that a chord at a velocity of 100 stays clear of the soft limiter, with every drawbar out or on the reed piano (`tests/headroom.test.js`).
- Percussion uses the 4' or the 2 2/3' wheel of each key, on the first key of a run (no other key held), and is global: one envelope, which every key sounding hears while it lasts. The percussion is not taken from the 1' drawbar when it is on, as on a real Hammond, because that makes the 1' behave differently from the others.
- The scanner is a single swinging delay of up to 0.5 ms each side at 6.9 Hz (V1, V2, V3 are 0.15, 0.3 and 0.5 ms), and the chorus mixes it half and half with the dry sound. The real scanner has nine taps and its own character; this one is a vibrato and a chorus.
- Each piano is four modes struck by a unit-area pulse and then bent by the pickup: m + 2 b m², b depending on the model and the blow, the DC of which is high-passed away. The tine's modes are a clamped rod's (1, 6.27, 17.55, 34.4), the reed's are plausible rather than measured, and the felt piano's are nearly harmonic with a slight stretch. The pitch of a mode falls with the note and the time falls with it (6 s at middle C for the tine).
- A note-off puts the damper on a piano string (the modes die 14 times as fast); the pedal holds the damper off. An organ ignores the pedal.
- Drive is the soft ADAA clipper from JigDistort at 1 with the signal multiplied by the drive and the result by its square root's reciprocal. It is not oversampled; the ADAA takes the edge off the aliasing.
- The rotary: a split at 800 Hz by the LR4 crossover, the horn turning at 0.8 or 6.7 Hz (inertia 0.7 s), the drum at 0.67 or 5.8 (inertia 2.5 s), two microphones a quarter turn apart, each reading the delay (0.35 and 0.4 ms swing) and an amplitude swing (45% and 30%). Off is a 30 ms cross-fade to the dry sound.
- The mod wheel on channel 1 flips Slow and Fast. Sixteen voices only: a chord of more than sixteen keys takes the oldest, and the organ's 91 keys are not all available at once.
- Not built: drawbars drawn as drawbars, the generated panel being used instead.
