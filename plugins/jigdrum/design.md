# JigDrum: Drum Kit

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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

Pan comes from the Kit, which places each drum as on a stage.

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

A pad grid with each voice's name, which plays on click and on Enter or Space, plus the
per-voice controls for the selected pad.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Voice allocator (one voice per drum, plus choke groups) | `voice` | to write |
| Envelopes | `envelope` | to write |
| Oscillators, noise | `osc`, `random` | to write |
| SVF band-passes | `svf` | to write |
| Modal resonators (toms) | `physical` | to write (shared with JigPerc) |
| Small reverb (room) | `reverb` | to write (JigVerb) |
| Saturation stage, Output | `stage` | Saturation to write; Output exists |

### Tests and specifications

- Each mapped note produces sound, and an unmapped note produces none.
- A closed hat chokes a sounding open hat within 5 ms.
- Tune +12 doubles the kick's measured fundamental, ±2%.
- Decay 50% halves the time to −60 dB, ±10%.
- Velocity scales level, so velocity 64 is 6 ± 2 dB below velocity 127.
- The output is deterministic for the same MIDI, because noise is seeded.

### Reference

`~/github/downspout/plugins/thumper` (kick), `snatch` (snare), `tops` (hats and cymbals) and
`clatter` (other percussion), plus `drumkit` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- One stereo output in the first version. The format allows more than one output (`jig:audioOutputs`); the limit is the crate's `Io`, which has two output channels. Extend `Io` and the processor template when a plugin first needs several outputs, and JigDrum then gains outputs for each group.
- Seven voice groups with four controls each, not eleven voices with five. Pan is set by Kit, and each group's members share its controls. That is 32 ports.
