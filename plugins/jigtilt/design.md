# JigTilt: Tilt and Tone

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

One control that makes a whole mix warmer or brighter without touching its balance at one
frequency. JigTilt turns the spectrum about a pivot like a see-saw: whatever it adds on one
side of the pivot it takes away on the other, in a straight line of dB against octaves. It is
the master-bus EQ for when JigEQ is more than the job needs. Optional low and high cuts tidy
the extremes.

## Quick start

1. Leave **Pivot** at 1 kHz.
2. Move **Tilt** up to brighten (the highs rise and the lows fall), or down to warm.
   Small amounts are usually enough: 0.5 to 1.5 dB per octave.
3. Move **Pivot** to choose which frequency stays where it was.
4. Use **Output** to match levels, so you judge the tone and not the loudness.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Pivot | `pivot` | 20 Hz to 20 kHz, logarithmic | 1 kHz | The frequency the tilt turns about. Its level never changes |
| Tilt (dB/oct) | `tilt` | −6 to +6 dB per octave | 0 | Positive brightens, negative darkens. 0 is exactly transparent |
| Low cut | `low_cut` | Off, 20, 30, 40, 60, 80 Hz | Off | A 12 dB/oct high-pass below the tilt |
| High cut | `high_cut` | Off, 12, 15, 18, 20 kHz | Off | A 12 dB/oct low-pass above the tilt |
| Phase | `phase` | Zero latency, Linear | Zero latency | Linear phase tilts without smearing transients or shifting the bands against each other, at the cost of latency |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

The tilt line is held within ±18 dB at its ends, so a steep tilt with an extreme pivot cannot
run away at 20 Hz or 20 kHz. Where it meets the clamp the corner is rounded, by up to about
3 dB at 6 dB/oct, because no ladder of shelves can follow a kink. Anywhere else the line holds
within 0.5 dB from 20 Hz to 20 kHz.

Moving Pivot, Tilt or the cuts is click-free: the first two glide over about 20 ms, and a cut
fades in or out rather than switching.

## Inputs, outputs and latency

- Stereo in, stereo out. Both channels always receive the same curve.
- Zero latency by default. At the default (Tilt 0, cuts Off) the output is the input, bit for
  bit.
- Linear phase adds 4224 frames (88 ms at 48 kHz): 4096 for the half-length of its 8192-tap
  kernel, and 128 for the convolver's block. The host is told, and the figure is in the
  editor's text.
- Switching phase changes the latency, so it is done in silence: the sound dips over a few
  milliseconds, the path changes, and it comes back. Choosing Linear also waits for its
  filter to be built, about a tenth of a second, so the change is not instant.

## How it works

```
in L/R → tilt (shelf ladder, or linear-phase kernel) → low cut → high cut → output → out L/R
```

The straight line is built from first-order shelves, one every third of an octave, each
lifting or cutting by a third of the tilt in dB. They run from where the line reaches ±18 dB
(or the edge of the audible range) either side of the pivot, and the whole ladder is
normalised so the pivot is at exactly 0 dB. Each shelf is a matched section, so the line holds
to 20 kHz without cramping near Nyquist. Spacing the shelves every half octave left about
0.5 dB of ripple at 6 dB/oct, which is why it is a third.

In Linear phase the same ladder and cuts are sampled as a magnitude, made into a symmetric
8192-tap kernel (Blackman windowed), and convolved, so the magnitude is the same and the
phase is a pure delay. The kernel is made a slice per block, from where the controls are
heading rather than where they glide, then crossfaded in, so moving a control in Linear
phase is click-free but follows a tenth of a second behind. The convolver hears the input
all the time, so it is warm when Linear is chosen.

## Editor

The response over a live spectrum, with two handles on it.

- **P** is the pivot. Drag it sideways, or use the arrow keys.
- **T** sits two octaves from the pivot, on the curve. Drag it up or down to tilt, or use Up
  and Down (0.1 dB/oct), Page Up and Page Down (0.5), and Home for flat.
- Holding Shift makes the keys finer.

The curve is the tilt line with the cuts and Output added, and is the same to within 0.7 dB
as the module plays (a Node test holds them together), except at the corner where the line
meets its clamp. Below the graph a sentence says everything it shows: the pivot, the tilt, the
gain at 100 Hz and 10 kHz, the cuts, and the phase mode with its latency. Every handle
announces its value to a screen reader.

## Not yet

- **Presets.** The format has no preset mechanism of its own yet.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Tilt: a ladder of matched first-order shelves about a pivot, clamped | `tilt` | built here. JigSpect reuses it for slope compensation |
| Matched shelf sections, and the cuts | `eq` | exist |
| Linear-phase path | `linear` (`LinearPhase`), lifted out of JigEQ | built; JigEQ uses it too, bit for bit |
| Spectrum for the editor | `spectrum` | exists |
| Output stage | `stage::Output` | exists |
| Curve drawing | `ui/curves.js` | still to write: this editor and JigEQ's each draw their own curve, sharing the grid and spectrum code only by copy |

### Tests and specifications

All pass. In `crates/jig-dsp/src/tilt.rs` (the block) and `plugins/jigtilt/src/tests.rs`,
`tests/jigtilt.test.js` (the plugin):

- Tilt 0 is bit-transparent, in Rust and through the built module.
- The response follows the line within 0.5 dB, measured on a sixth-octave sweep, at pivots of
  100 Hz, 1 kHz and 10 kHz and tilts from −6 to +6 dB/oct, and within 3 dB in the corner at
  the clamp.
- The pivot is within 0.05 dB of 0 dB at every tilt, measured with sines through the plugin.
- The two channels are identical for identical input.
- The cuts are 3 dB down at their corners and flat above (low) or below (high), and Off is off.
- Sweeping Tilt and Pivot together for two seconds produces no step beyond what the signal
  could make itself.
- Stable at every extreme of pivot and tilt, and at 22.05, 44.1 and 96 kHz, with silence
  after noise giving silence.
- The same output in blocks of 128 as in blocks of 1, 37, 100 and 7.
- A non-finite input sample comes out as silence, not a stuck filter.
- Linear phase: an impulse is symmetric about the reported latency (4224 frames); its
  magnitude is within 0.7 dB of the zero-latency path, cuts included; at the default it is
  the input delayed, within −60 dB; and a control moved in Linear phase is heard, without a
  click.
- The latency is reported when the path changes, and returns to 0.
- Switching phase back and forth four times during a tone produces no step beyond the
  tone's own. Taking the dip out makes this fail (a step of 0.6 against a limit of 0.05).
- The spectrum reading peaks in the right band for a 1 kHz sine.
- The editor's curve matches the module within 0.7 dB, including the cuts and the output
  gain (Node test, as for JigEQ), and the editor's cut tables are the module's.

### Reference

The idea of a pivoted tilt is from `~/github/downspout/plugins/tilt` (its ±24 dB clamp and
its angle control), but the design here is a single dB/oct control with a ±18 dB clamp, and
the minimum-phase path is a ladder of matched shelves rather than its shelf/ladder cascade.

### Decisions (provisional, 2026-12-20)

- Linear phase uses a longer kernel than JigEQ's: 8192 taps, so the line holds to 20 Hz. The
  kernel code is shared with JigEQ (`LinearPhase`), with the length as a parameter. Its
  latency is 4224 frames, not 4096: the convolver's own block counts.
- Switching phase is made in silence, since the latency changes. Choosing Linear waits for
  its kernel first, so it starts in tune. A crossfade between the two paths was the
  alternative, but they are the same sound at different delays, so it would comb filter.
- The cuts stay, as `docs/plugins.md` asks, but are one port each with fixed 12 dB/oct slopes
  and stepped frequencies. This makes four ports two, and every position means something.
- The module's size matters to the data-section guard in `tests/modules.test.js`: `libm`'s
  `exp2`, `log2`, `logf` and `expf` each bring a lookup table, and using them took the data
  from 754 to 4850 bytes. The code uses `exp`, `log` and `pow`, which other plugins already
  link.
