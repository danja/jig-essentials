# JigString: Physical Modelling Strings

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Strings made from physics: plucked (guitar, harp, koto), bowed (violin, cello) and hammered
(dulcimer, piano-like), each through a resonating body. Modelled strings respond to how they
are played. A harder pluck is brighter, and a slower bow is softer.

## Quick start

1. Choose an **Excitation**: Pluck, Bow or Hammer.
2. Choose a **Body**.
3. Play. Velocity sets the force. For bowing, use the mod wheel or MPE pressure for bow
   pressure.
4. Move **Position** nearer the bridge for a thinner, brighter tone.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Excitation | `excitation` | Pluck, Bow, Hammer | Pluck | |
| Body | `body` | None, Guitar, Violin, Cello, Harp, Box | Guitar | The resonator the string drives |
| Position | `position` | 2 to 50% | 15% | Where the string is plucked, bowed or struck |
| Brightness | `brightness` | 0 to 100% | 50% | How slowly the highs decay |
| Decay | `decay` | 10 to 400% | 100% | |
| Stiffness | `stiffness` | 0 to 100% | 10% | Inharmonicity, as in piano strings |
| Bow pressure | `bow_pressure` | 0 to 100% | 50% | Bow mode. Also the mod wheel or MPE pressure |
| Damping | `damping` | 0 to 100% | 30% | How fast a released note stops |
| Voices | `voices` | 1 to 16 | 8 | |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- MIDI in (velocity, pressure, pitch bend, MPE), stereo out. No latency.

## How it works

```
note → excitation (pluck: shaped burst; bow: friction curve; hammer: felt model)
     ↔ string (waveguide with dispersion allpass and loss filter, tuned to the note)
     → body (modal bank, or short convolution) → sum → output → out L/R
```

## Editor

None at first: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Waveguide with dispersion | `physical` | to write (shared with JigWind) |
| Allpass chain (dispersion) | `allpass` | to write |
| Bow friction nonlinearity | `physical` | to write |
| Modal body | `physical` | to write (JigPerc) |
| Voice allocator, MIDI and MPE | `voice`, `midi` | to write |
| Output | `stage` | exists |

### Tests and specifications

- A plucked note 69 measures 440 Hz ±2 cents with Stiffness 0.
- Stiffness raises upper partials above their harmonic positions, as a stiff string's
  formula predicts, within 5%.
- Pluck position p suppresses harmonics at multiples of 1/p by 20 dB or more.
- A sustained bowed note is stable, with bounded output, for 60 s.
- Release with Damping 100% reaches −60 dB within 100 ms.

### Reference

`monochord` in JigDAW (a waveguide string).
