# JigKeys: Organ and Electric Piano

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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

Drawbars drawn as drawbars, with each one a keyboard-operable slider with its footage and
value as text. Later, a rotary speed indicator.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Tonewheel bank (sine table, fixed wheels) | `osc` | to write |
| Scanner vibrato (delay-line chain) | `delay` | to write |
| Modal pair for tines and reeds | `physical` | to write (JigPerc) |
| Rotary (LR4 crossover, modulated delays) | `crossover`, `delay`, `lfo` | crossover exists |
| Saturation stage | `stage` | to write (JigDistort) |
| Voice allocator, MIDI | `voice`, `midi` | to write |
| Output | `stage` | exists |

### Tests and specifications

- Organ: a key with only the 8' drawbar at 8 sounds the key's fundamental, within the
  tonewheel ratios' known error (under 1 cent).
- Each drawbar step is 3 dB, ±0.3 dB.
- Percussion fires on the first key of a legato run and not on the next.
- Rotary Fast: horn rotation 6.7 Hz ±0.2 after the speed-up time.
- Tine piano: note 69 is 440 Hz ±2 cents, and velocity changes brightness as well as level.

### Reference

- `~/github/downspout/plugins/wheelhouse`, a tonewheel organ.
- `~/github/downspout/plugins/whirligig`, a rotary speaker.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- One plugin, as `docs/plugins.md` lists it. Controls for one instrument family begin their comment with it ("Organ: ...", "Pianos: ..."), following the collection's convention for mode-specific ports (`docs/common-ui.md` section 3). Splitting into an organ and an electric piano stays an option if the panel proves confusing.
