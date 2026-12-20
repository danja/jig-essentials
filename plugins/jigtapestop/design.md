# JigTapeStop: Tape Stop

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

The sound of a tape machine or turntable losing power: pitch and speed fall together to a
standstill, then spin back up and rejoin the live signal. Trigger it from a control, from a
MIDI note, or when the transport stops.

## Quick start

1. Automate **Stop**, or press it, to stop the tape. Release it to start again.
2. Set **Stop time** for how long the slowdown takes, and **Curve** for its shape.
3. Set **Start time** for the spin back up, or 0 to cut straight back in.
4. To end a song with a tape stop, set **Trigger** to Transport.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Trigger | `trigger_source` | Control, MIDI, Transport | Control | What stops the tape |
| Stop | `stop` | Playing, Stopped | Playing | Control trigger: automate this |
| Stop time | `stop_time` | 20 to 4000 ms, logarithmic | 800 ms | Full speed to standstill |
| Start time | `start_time` | 0 to 4000 ms | 300 ms | Standstill to full speed. 0 cuts straight back in |
| Curve | `curve` | 0.5 to 4 | 1.5 | Speed is (1 − t/T)^Curve. Higher drops early and lingers |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

- **MIDI**: any held note stops the tape. Releasing every note starts it again.
- **Transport**: the tape stops when the host transport stops, and starts when it plays.
  The slowdown plays from what was already recorded, so it is heard even if the input
  falls silent.

## Inputs, outputs and latency

- Stereo in, stereo out, MIDI in. Uses the host transport for the Transport trigger.
- No latency. When idle, the output is the input, sample for sample.

## How it works

```
in L/R → buffer → variable-rate read head (speed from the stop/start curve) → output → out L/R
```

After a stop the read head lags behind the live input. Spinning up takes the speed from 0 back
to 1x along the mirror of the stop curve, then a 20 ms equal-power cross-fade takes the output
back to the live signal, however far behind the head is.

## Editor

Meters only: the tape's speed, in percent.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Variable-rate read head over a buffer (cubic interpolation) | `delay::FractionalDelay`, the lag moved each sample | exists |
| Curve | in the plugin | one number `w`, speed = w^curve |
| Output | `stage` | exists |

### Tests and specifications

- When idle, the output is bit-transparent, and so it is again after a spin-up and the cross-fade.
- Stop time T: the speed (the reading) follows (1 − t/T)^Curve within 1% at 25, 50 and 75% of T, and is 0 at T.
- Pitch at half speed is an octave down, within 5 cents.
- Start time 0 cuts straight back in; a change of mind mid-slowdown makes no step bigger than 0.1.
- A transport stop at frame f starts the slowdown at f, in blocks of 128 or 64 (the host's
  transport is read at the start of a block, so f is a block boundary). MIDI: any held note
  stops the tape; it starts when the last is released.
- Rejoining produces no sample step larger than the signal's own.

### Reference

`~/github/downspout/plugins/spindown`, for the speed curve and the catch-up after a stop.

### Decisions (provisional, 2026-12-20)

- The host keeps calling the plugin while the transport is stopped, so the slowdown can play
  out. If a host turns out not to, the Transport trigger is dropped. Check this in Jiggy
  before building.
- The first design said spin-up would run faster than 1x until the head caught up. It does not:
  after a long stop the lag is seconds, and racing through it would sound like a different
  effect. Spin-up is the mirror of the stop curve, then a cross-fade. The head's buffer holds
  5.4 s at 48 kHz; a longer standstill reads from the oldest sample it has.
- At a standstill the output is silent: the sound is faded to nothing as the speed falls below
  5%, rather than holding one sample as a DC level.
