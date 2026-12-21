# JigComp: Four-band Compressor

> **Status: built (2026-12-21).** Everything above "Building notes" is the manual.

## What it is for

A compressor that can be one full-range band or up to four, split by crossovers that sum flat.
Each band compresses above its threshold and, below a second threshold, can expand or lift quiet
passages. It can be keyed from its own input or a sidechain, in Left/Right or Mid/Side, and
linked across the channels to keep the stereo image.

## Quick start

1. Leave **Bands** at 1 for an ordinary compressor. Raise it when different parts of the
   spectrum need different treatment.
2. Set **Threshold** and **Ratio** for band 1; **Knee** at 6 dB is a gentle start, 0 is hard.
3. Use **Below** to expand or lift quiet passages; leave it Off until needed.
4. Match the level with each band's **Makeup**, then the global **Output**. Watch the gain
   figures in the editor rather than guessing.

## Controls

The shared **Link**, **Stereo mode**, **Mix** and **Output** ports are global. Each band has the
same run of ports, grouped Band 1 to Band 4.

| Global control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Bands | `bands` | 1, 2, 3, 4 | 1 | How many bands the crossovers make |
| Crossover low / mid / high | `crossover_low` etc. | 20–2000, 200–8000, 1000–18000 Hz | 200 / 1000 / 5000 | Where the bands divide. Kept in order with a gap |
| Link | `link` | 0–100% | 100 | How far the channels share one gain |
| Stereo mode | `stereo_mode` | L/R or M/S | L/R | Compress sides or centre separately in M/S |
| Mix | `mix` | 0–100% | 100 | Blend with the uncompressed signal, in phase |

| Band control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Threshold | `b<n>_threshold` | −60 to 0 dB | −18 dB | Level above which the band compresses |
| Ratio | `b<n>_ratio` | 1 to 20 | 4 | 4 dB over becomes 1 dB over. 1 is off |
| Knee | `b<n>_knee` | 0 to 24 dB | 6 dB | Width of the bend around the threshold |
| Attack | `b<n>_attack` | 0.1–200 ms | 10 ms | How fast gain falls when the level rises |
| Release | `b<n>_release` | 5–2000 ms | 150 ms | How fast gain recovers |
| Makeup | `b<n>_makeup` | −12 to +24 dB | 0 dB | Gain after compression |
| Below | `b<n>_lower_mode` | Off, Expand, Upward compress | Off | What happens under the lower threshold |
| Lower threshold | `b<n>_lower_threshold` | −80 to 0 dB | −50 dB | Level under which the lower stage acts |
| Lower ratio | `b<n>_lower_ratio` | 1 to 8 | 2 | Strength of the lower stage. Lifts cap at 24 dB, cuts at 80 dB |

An external key on inputs 3 and 4 replaces the main input as the detector. With no key
connected, the band listens to itself.

## Inputs, outputs and latency

- Stereo in, stereo out, with an optional stereo key.
- Zero latency at every setting: crossovers and gain smoothing add no lookahead.
- At unity (ratio 1, both lower stages Off, makeup 0, mix full) the output is the input, bit for
  bit, at every band count.

## How it works

```
in L/R ─┬─ [LR4 crossover split, allpass-compensated] → per-band level → curve → smooth → gain
        └─ the same bands summed without gain ─────────────────────────→ Mix dry
key L/R ─ split the same way (sidechain if connected, else the main input)
```

The Link step pulls the two channels' gains together; in Mid/Side it links the two centres and
the two sides. The static curve is soft-kneed and its lower stage is capped, matching
`jig_dsp::GainComputer`. Crossover frequencies glide over about 30 ms, held at least 25% apart.
Mix uses the band sum taken before gain, so a parallel blend is in phase with the compressed
sound.

## Editor

Four small transfer curves, one per active band: input dB across, output dB up, the unity line,
and a dot at the band's live level. Under each are the gain movement in the last interval and
the level. A text equivalent in each curve's title says its threshold, ratio, knee and lower
stage. The bars are decoration; every figure is text. All controls remain in the generated
panel (contract section 9.2).

`ui/curves.js` holds the static curve; a Node test checks its caps against `dynamics.rs` and the
plugin test checks the module against its curve.

## Not yet

- Lookahead and a sidechain filter (the crossover itself filters each band's key).

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Flat-summing LR4 crossover | `jig_dsp::Crossover` | exists |
| Static curve, lower stage | `jig_dsp::GainComputer`, `Lower` | exists |
| Gain smoothing, link, mix, output, stereo | `jig_dsp` stages | exist |
| Curve drawing | `ui/curves.js` | exists, inlined into the editor |

### Tests and specifications

`plugins/jigcomp/src/tests.rs` and `tests/jigcomp.test.js`: unity is bit-transparent at every
band count; bands compress only their own range; a connected key drives the gain; M/S compresses
the centre alone; the lower stage lifts or lowers quiet signals; a steady tone follows the static
curve; link spreads the gain; makeup and mix behave; silence and extremes stay finite; the
editor reads the readings the module writes and draws the caps the module uses.
