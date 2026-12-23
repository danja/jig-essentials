# JigString: Physical Modelling Strings

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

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
| Waveguide: delay line with fractional delay, loss filter, tuning from phase delays | `waveguide::{Line, Loss}` | exists (JigWind shares it) |
| Allpass chain (dispersion) | `waveguide::Dispersion` | exists |
| Bow friction nonlinearity | in the plugin | STK's table, `1 / (|slope dv| + 0.75)^4`, between two delay lines |
| Modal body | `modal::Modal` | exists; one body shared by all voices, since it is linear |
| Voice allocator, MIDI and MPE | `voice::{Voices, Midi}` | exists |
| Output | `stage` | exists |

### Tests and specifications

- A plucked note measures in tune to ±2 cents with Stiffness 0, at notes 36, 45, 57, 69, 81 and 93 (the loop is tuned from the phase delay of each piece in it, at the note's own frequency). A bowed note 57 is tuned to within 0.01 cent.
- Stiffness sharpens the upper partials and more the higher they are: at 90% on note 45 the 2nd, 4th and 8th partials are 2.6, 13.6 and 45.6 cents sharp. That is steeper than n² (the all-pass is not a stiff-string formula), so the test asks only for a rise with the 8th over 2 times the 4th.
- Pluck position p suppresses harmonics at multiples of 1/p by 20 dB or more (p 20%: the 5th and 10th harmonics against their neighbours).
- A sustained bowed note is stable for 60 s: finite, under 1, its level at the end within 3 dB of its level at the start. Lifting the key lifts the bow and it dies. Bow pressure, the mod wheel and a hammer's hardness change the tone.
- Release with Damping 100% reaches over −60 dB within 100 ms; at 0% a released string rings on within 12 dB; a quiet released voice is freed.
- Pitch bend retunes (a full bend up is +2 semitones ±8 cents); all five bodies sound, differ and stay under 1; the voice limit holds; the extremes (all ports at both ends, 16 low notes, bow) stay finite and under 1.

### Reference

`monochord` in Jiggy (a waveguide string).

### Decisions (2026-12-20)

- The loop's delay is tuned, not nominal: the line's own delay is the period less what the loss filter and the dispersion all-passes add at the note's frequency, and the fractional part is found so that the interpolator's phase delay at that frequency makes up the rest. Linear interpolation is used so the bend can change the delay smoothly; it darkens the highs a little, which Brightness can offset.
- Brightness 0 to 100% maps to a loss filter from the average of two samples to none (0.15 to 1). The loop gain is then set so the fundamental falls 60 dB in the decay time (4 s at 220 Hz, 100%, longer for lower notes and shorter for higher), whatever the filter costs it.
- Stiffness: four first-order all-passes of one coefficient, from −0.5 to −0.92 (none at 0). The delay they take from the upper partials rises very fast near −1, so most of the range is above 50%. At the default 10% the effect is under a cent.
- Pluck: a half-sine window of low-passed noise, one period long, whose low-pass opens with velocity; then a comb (x − x delayed by the position) puts the pluck at its place. Hammer: the derivative of a raised-cosine contact, 0.2 to 3 ms (zero mean, so the loop holds no DC), and the same comb. Bow: two delay lines meeting at the bow with STK's friction table; the bow's speed is 0.03 + 0.2 velocity, ramping in over 60 ms and out over 30.
- Bow pressure is the port plus half the mod wheel plus half the channel pressure, to 1. MPE per-note pressure comes through the channel pressure of the note's own channel.
- Release: the loop's gain falls to the Damping time (5 s at 0%, 0.08 s at 100%) and the note-off lifts the bow. A string quiet for 0.2 s after release frees its voice.
- The body is one modal bank of eight modes for the five bodies, fed the mono sum of all the strings, and mixed with the dry string (0.55 dry and 1.2 body). The modes are plausible, not measured from any instrument.
- Lowest pitch: a note below about 25 Hz at 48 kHz is raised to the delay line's longest length. Pitch bend is read once every 32 frames.
- The output is soft-limited as in JigSynth, and is 8 dB down before it, so that a chord at a velocity of 100 stays clear of the limiter even with no body (`tests/headroom.test.js`).
