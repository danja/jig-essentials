# JigPerc: Physical Modelling Percussion

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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
        → modal bank (up to 32 resonators; frequencies from Object, decays from Material,
          gains from Position) → resonator → pan → sum → output → out L/R
```

## Editor

None at first: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Modal resonator bank | `physical` | to write. JigPerc is its first user; JigDrum's toms reuse it |
| Voice allocator, MIDI state | `voice`, `midi` | to write |
| Seeded noise | `random` | to write |
| Output | `stage` | exists |

### Tests and specifications

- Note 69 on a Bar gives a fundamental of 440 Hz ±2 cents.
- Bar mode ratios are within 1% of the ideal free-free bar (1, 2.756, 5.404) at
  Inharmonicity 0.
- Striking at the centre of a bar (Position 50%) suppresses the even modes by 20 dB or more.
- Decay 50% halves the time to −60 dB, ±10%.
- No denormal stall as modes decay into silence.

### Reference

`moka` in JigDAW (modal synthesis).
