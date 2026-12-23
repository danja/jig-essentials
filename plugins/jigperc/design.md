# JigPerc: Physical Modelling Percussion

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Struck instruments made from physics rather than recordings: marimba, vibraphone, glass,
bells, gongs, steel plates and drums. Choose a material and a shape, then where and how hard
it is struck. Because it is modelled, every note is slightly different, as a real one is.

## Quick start

1. Choose an **Object** (Bar, Plate, Membrane, Bell) and a **Material** (Wood, Metal, Glass,
   Skin).
2. Play notes: pitch follows the keyboard.
3. Move **Position** to strike nearer the edge (brighter) or the centre (rounder).
4. Choose a **Mallet**, from soft (warm) to hard (bright).

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Object | `object` | Bar, Plate, Membrane, Bell | Bar | Sets the pattern of modes |
| Material | `material` | Wood, Metal, Glass, Skin | Wood | Sets damping and how highs decay |
| Decay | `decay` | 10 to 400% | 100% | |
| Position | `position` | 0 to 100% | 30% | Where it is struck |
| Mallet | `mallet` | Soft, Medium, Hard, Stick | Medium | Hardness of the strike |
| Resonator | `resonator` | 0 to 100% | 0% | A tube under each bar, as on a marimba |
| Inharmonicity | `inharmonicity` | −100 to +100% | 0% | Moves the upper modes away from their ideal ratios |
| Voices | `voices` | 1 to 16 | 8 | |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- MIDI in (velocity sets strike force; aftertouch damps), stereo out. No latency.

## How it works

```
note-on → mallet excitation (shaped noise burst, by hardness and force)
        → modal bank (16 resonators; frequencies from Object, decays from Material,
          gains from Position) → resonator → pan → sum → output → out L/R
```

## Editor

None at first: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Modal resonator bank | `modal::Modal<N>` | exists. JigPerc is its first user; JigKeys's tines and JigString's body will be |
| Voice allocator, MIDI state | `voice::{Voices, Midi}` | exists |
| Seeded noise | in the plugin | a counter-based hash (`jitter`) makes each strike's small differences; the strike itself is a raised-cosine pulse, no noise |
| Output | `stage` | exists |

### Tests and specifications

- Note 69 on a Bar gives a fundamental of 440 Hz ±2 cents (and note 57 gives 220).
- Bar mode ratios are within 1% of the ideal free-free bar (1, 2.756, 5.404) at
  Inharmonicity 0. At −100% the second mode is the octave (±4 cents); at +100% it is over 1% higher.
- Striking at the centre of a bar (Position 50%) suppresses the even modes by 20 dB or more.
- Decay 200% halves how far a mode falls in the same time (20 dB over a second at 100% is 10 dB at 200%, ±15%).
- The mallets get brighter in order, a stick over twice as bright as a soft mallet; velocity raises the level (and brightens, by the shorter contact); each strike differs from the last by under 15% in level but not bit for bit, while the same sequence is repeatable.
- The resonator raises the fundamental against the second mode by 2.5 times; every object and material sounds, stays under 1, and ends (all voices free within 18 s); aftertouch at full cuts the tail by 10 dB or more; the voice limit holds.
- No denormal stall as modes decay into silence (the bank flushes tiny states).

### Reference

`moka` in Jiggy (modal synthesis).

### Decisions (2026-12-20)

- Mode frequencies are tables of 16 per object: the free-free bar (exact for the first six, then the (n + 1/2)^2 law), a free circular plate, the ideal circular membrane and a church bell's partials. They are approximations, not finite-element results.
- Position uses sin(n π x) for the n-th mode as the mode's gain, with a small floor and x kept off the very edge. It is exact for a simply-supported bar and a stand-in for the others. At 50% the even modes of a bar lose over 20 dB.
- Damping is T0 / (1 + a (ratio − 1)^b) with T0 scaled by (440/f)^0.5, so higher notes and higher modes die sooner. Material gives T0, a and b: wood 0.9 s, metal 6 s, glass 3.5 s, skin 0.45 s at 440 Hz.
- The strike is a unit-area raised-cosine pulse whose width is the mallet (3.5, 1.4, 0.6 and 0.2 ms) scaled by 1.4 − 0.8 velocity. So a harder mallet and a harder blow both reach higher modes.
- Every strike moves the upper modes by a repeatable pseudo-random few tenths of a percent and the gains by ±10%, from a counter, so it is always the same sequence of strikes, never the same strike twice.
- The note-off is ignored; the pitched voices ring out (a bar does). A note-on for a sounding voice's own note takes that voice and cuts its tail, with a click. Aftertouch (channel pressure) damps up to ten times as fast.
- No oscillators and no filters: the only nonlinearity is the output soft limit. The output is 8 dB down before it, so that a chord of bars, plates or bells at a velocity of 100 stays clear (`tests/headroom.test.js`). Three membranes struck together still reach it.
