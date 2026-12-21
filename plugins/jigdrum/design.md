# JigDrum: Drum Kit

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

A synthesised drum kit on the General MIDI drum map: kick, snare, hi-hats, toms, cymbals and
percussion. Every voice is synthesised, not sampled, so each can be tuned, shortened or
reshaped without loading anything.

## Quick start

1. Send MIDI drums to it, on any channel, using the GM drum map (36 kick, 38 snare, 42
   closed hat, and so on).
2. Choose a **Kit** to start from.
3. Shape each group (kick, snare, hats, toms, cymbals and so on) with its **Tune**,
   **Decay**, **Tone** and **Level**.
4. Add **Room** for space and **Drive** for weight.

## Controls

Kit-wide:

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Kit | `kit` | Acoustic, Electronic, 808, 909, Brushes | Acoustic | Sets every voice's engine and starting values |
| Room | `room` | 0 to 100% | 15% | A short ambience on the whole kit |
| Drive | `drive` | 0 to 24 dB | 0 dB | Saturation on the whole kit (shared Saturation stage) |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

Per group: kick (`kick_`), snare (`snare_`), closed and pedal hats (`hat_`), open hat
(`open_`), toms (`toms_`), cymbals, meaning crash and ride (`cym_`), and hand percussion,
meaning clap, rim and the other GM percussion (`perc_`):

| Control | Symbol | Range | Default |
|---|---|---|---|
| Tune | `<group>_tune` | −12 to +12 semitones | 0 |
| Decay | `<group>_decay` | 10 to 400% | 100% |
| Tone | `<group>_tone` | −100 to +100% | 0% |
| Level | `<group>_level` | −60 to +6 dB | 0 dB |

Each drum has its own place on the stage (crash left, ride right, toms spread by pitch, kick and snare centred); it is not a control.

The closed and pedal hats choke the open hat.

## Inputs, outputs and latency

- MIDI in, stereo out. No latency.

## How it works

```
MIDI note → GM map → voice (kick: pitched sine with pitch envelope and click; snare: tones + noise;
            hats and cymbals: six square partials + noise through band-passes; toms: membrane modes)
          → level, pan → sum → room → drive → output → out L/R
```

## Editor

The host's generated panel. A pad grid that plays on click needs the editor to send MIDI, which the editor runtime cannot yet do; until it can, the drums are played from a MIDI source.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Voice allocator (the same note retriggers its own voice) and MIDI parsing | `voice::{Voices, Midi}` | exists. Choke groups are in the plugin: the closed and pedal hats choke the open |
| Envelopes | in the plugin | a multiplier per sample (`fall`), 60 dB in the time given. `envelope::Adsr` is not used: a drum has no gate |
| Oscillators, noise | `osc::{Osc, Noise}` | exists |
| SVF band-passes | `filter::Svf` | exists |
| Modal resonators (toms) | in the plugin | two sines (1 and 1.59) with a pitch sweep. JigPerc's modal bank is a separate, richer block |
| Small reverb (room) | in the plugin | four damped combs and two all-passes a side. JigVerb's is its own; a shared `reverb` block is still to write |
| Saturation stage, Output | `stage` | Output exists; Drive is a tanh in the plugin, as JigDistort's shapers are not needed here |

### Tests and specifications

- Each of the 47 mapped notes (35 to 81) sounds, stays finite and under 1, is silent by 3 s and frees its voice; an unmapped note does nothing.
- A closed hat chokes a sounding open hat: its tail is under 1% (the choke is a 12 ms fall of 60 dB); a kick does not.
- Tune +12 doubles the kick's measured fundamental, ±2%.
- Decay 50% and 200% on the toms: the time to 40 dB down is under 0.7 and over 1.5 times the default's.
- Velocity scales level (velocity 40 is between 0.1 and 0.6 of 127); Level −12 dB is −12 ± 0.5 dB.
- Tone +100% is brighter than −100% on the snare; a hat is mostly high, a kick mostly low.
- The five kits differ; the 808's kick rings over 1.8 times the 909's. The room adds a tail 20 times the dry one; Drive raises the loudness and nothing passes 1 with all 47 drums at once.
- Placement: the crash is left, the ride right, the kick centred; a note-off does not cut a cymbal.
- The output is deterministic for the same MIDI, because noise is seeded.

### Reference

`~/github/downspout/plugins/thumper` (kick), `snatch` (snare), `tops` (hats and cymbals) and
`clatter` (other percussion), plus `drumkit` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- One stereo output in the first version. The format allows more than one output (`jig:audioOutputs`); the limit is the crate's `Io`, which has two output channels. Extend `Io` and the processor template when a plugin first needs several outputs, and JigDrum then gains outputs for each group.
- Seven voice groups with four controls each, not eleven voices with five. Pan is set by Kit, and each group's members share its controls. That is 32 ports.
- Note-off is ignored: a drum plays out. The voice allocator still sees the key go up and the voice is freed when its envelope ends.
- A voice per note (16 voices, the same note retriggering its own): a roll of one drum restarts it, which is how a real drum's head behaves.
- The velocity curve is 0.15 + 0.85 v^1.5, so the softest hit is audible and a mid hit is a third of full.
- Every voice is mono and panned with equal power; the room is fed the mono sum and has two decorrelated sides.
- The output is soft-limited as JigSynth's is, so forty drums at once cannot clip.
- The Kit is read when a drum starts, so changing it does not alter drums already sounding.
- Drive is a plain tanh, not oversampled: the drums are already noise-like, and the aliasing from a tanh of a kick is below its own harmonics. Revisit if it is heard.
