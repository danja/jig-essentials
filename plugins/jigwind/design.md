# JigWind: Physical Modelling Wind

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Wind instruments played by breath. There are reed (clarinet, saxophone), lip-reed (trumpet,
trombone) and flute models. Breath and expression come from a breath controller, MPE, the
mod wheel or velocity, so phrases swell and fade like a real player's.

## Quick start

1. Choose a **Model**.
2. Play notes. Velocity sets the starting breath. For continuous control, use a breath
   controller (CC 2), the mod wheel, or MPE pressure.
3. Raise **Noise** for a breathier tone, and **Vibrato** for movement.
4. Push **Pressure** high to make the instrument overblow into its upper register.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Model | `model` | Clarinet, Saxophone, Trumpet, Flute | Clarinet | Reed, conical reed, lip-reed or jet |
| Breath source | `breath_source` | Velocity, Breath (CC 2), Mod wheel, Pressure | Velocity | What controls breath during a note |
| Pressure | `pressure` | 0 to 100% | 60% | Scales the breath. High values overblow |
| Embouchure | `embouchure` | 80 to 120% | 100% | Lip or reed tension against the bore |
| Tone | `tone` | 0 to 100% | 50% | Opens the bell for a brighter sound |
| Noise | `noise` | 0 to 100% | 10% | Breath noise |
| Vibrato | `vibrato` | 0 to 100% | 0% | |
| Vibrato rate | `vibrato_rate` | 3 to 8 Hz | 5 Hz | |
| Voices | `voices` | 1 to 8 | 1 | One is monophonic, with legato |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- MIDI in, stereo out. No latency.

## How it works

```
breath (velocity, CC, pressure) → excitation (reed table, lip oscillator or jet)
                                ↔ bore (waveguide, tuned to the note, with loss filter) → bell filter
                                → output → out L/R
```

## Editor

None at first: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Waveguide with fractional delay and loss filter | `physical`, `delay` | to write; JigString shares the waveguide |
| Reed and jet nonlinearities | `physical` | to write |
| Voice allocator, MIDI and MPE state | `voice`, `midi` | to write |
| Seeded noise, LFO | `random`, `lfo` | to write |
| Output | `stage` | exists |

### Tests and specifications

- Each model sounds a pitch within 10 cents of the played note across its range at default
  settings. Waveguide tuning needs the fractional delay to compensate the loss filter's
  phase delay.
- Breath 0 is silent, and breath rising from 0 starts the note without a click.
- Stable at every setting: bounded output and no NaN for 60 s of held notes with maximum
  pressure.
- Deterministic for the same MIDI.

### Reference

`~/github/downspout/plugins/bore`, a lip-reed waveguide with register capture.
