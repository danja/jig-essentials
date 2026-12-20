# JigGate: Gate and Expander

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

Silences or lowers what lies between the notes: spill on a tom mic, hum between phrases, the
tail of a room. As a gate it closes fully. As an expander it lowers quiet passages gently by
a ratio. A sidechain lets one track open another, like a kick gating a noise burst.

## Quick start

1. Turn on **Key listen** and raise **Key high-pass** until spill from other sources
   (bass, kick) is gone from what you hear. Then turn Key listen off.
2. Lower **Threshold** until the gate opens on every note you want and stays shut between.
3. If it chatters on decaying notes, raise **Hysteresis**.
4. For a more natural result, reduce **Range** to 10 to 20 dB, or use an Expander mode.
5. Raise **Lookahead** if the first transient of each note is being cut.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Gate, Expander 2:1, Expander 4:1 | Gate | Expanders lower the level by their ratio below the threshold, down to Range |
| Threshold | `threshold` | −80 to 0 dB | −40 dB | Opens above this level |
| Hysteresis | `hysteresis` | 0 to 20 dB | 6 dB | Closes only below Threshold minus this |
| Range | `range` | 0 to 80 dB | 60 dB | The most it lowers the signal. 0 dB is transparent |
| Attack | `attack` | 0.01 to 100 ms, logarithmic | 1 ms | Opening time |
| Hold | `hold` | 0 to 500 ms | 50 ms | Stays open this long after the level falls |
| Release | `release` | 5 to 2000 ms, logarithmic | 150 ms | Closing time |
| Lookahead | `lookahead` | 0 to 10 ms | 0 ms | Opens before the note arrives. Reported as latency |
| Key high-pass | `key_hpf` | 20 Hz to 2 kHz | 20 Hz (off) | Shared Key filter stage. At 20 Hz it is off |
| Key low-pass | `key_lpf` | 1 to 20 kHz | 20 kHz (off) | Shared Key filter stage. At 20 kHz it is off |
| Key listen | `key_listen` | Off, On | Off | Plays the filtered key instead of the output |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out, and a stereo sidechain. One detector and one gain serve both
  channels, so the image never moves.
- Latency equals Lookahead and is reported. Changing it crossfades.

## How it works

```
key → key high-pass → key low-pass → RMS detector (fast) → open / hold / close state
    → attack and release → gain = −Range × (1 − open)
in L/R → lookahead delay → × gain → output → out L/R
```

## Editor

Meters only: the key's level and the gain reduction (to 60 dB), each with a text value.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Key, Output, Peak | `stage` | exist |
| Key filter | `stage::KeyFilter` | built here (high-pass and low-pass; listen is the plugin's, a smoothed crossfade to the key) |
| RMS detector | `detector::Rms` | built here (3 ms one-pole on the square of the louder channel) |
| Hysteresis gate state (open, hold, close) | `dynamics::GateState` | built here; JigVoc reuses it |
| Expander curve | `dynamics::GainComputer` (lower stage) | exists |
| Lookahead | `LookaheadGain` | exists |

### Tests and specifications

- Range 0 dB is bit-transparent at any threshold (with lookahead 0).
- A tone burst 10 dB above threshold opens fully. One 10 dB below closes to −Range within
  release plus hold, ±10%.
- Hysteresis: a level oscillating within the hysteresis band does not chatter.
- Lookahead L ms: the gain is fully open at the first sample of a burst that starts from
  silence, and latency equals L ms in frames.
- With an external key, the main input is gated by the key, not by itself.
- Key listen plays the filtered key.

### Reference

`~/github/downspout/plugins/gate` (detector, hysteresis and hold logic). The gate stage of
`~/github/downspout/plugins/silken` is a second reference.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Ratio is folded into Mode: Gate, Expander 2:1, Expander 4:1. Every position of every control then means something, and there is one port fewer.
- Hold and Hysteresis are for the Gate mode. An expander has neither: its gain follows the level.
- The key filters have no Off position. 20 Hz and 20 kHz, the ends of their ranges, are off.
- The gate's gain is smoothed with `GainSmoother`'s expansion half, which opens at once and then
  at the attack rate, and lets go at the release rate.
