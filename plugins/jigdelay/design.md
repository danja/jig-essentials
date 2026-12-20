# JigDelay: Delay

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Echoes, from a tight slapback to long, filtered, wandering repeats. It is clean by default.
Turn up its feedback filters, saturation and modulation and it becomes a tape or analogue
delay. Times follow the song's tempo or are set freely, and changing them never clicks.

## Quick start

1. With **Sync** on, choose a **Time** such as 1/8 dotted.
2. Set **Feedback** for how many repeats you want: 30% is a few, 80% is many.
3. On an insert set **Mix** to 20 to 30%, or on a send set it to 100%.
4. Lower **High cut** to make each repeat darker than the last. Raise **Drive** and
   **Wow** for tape character.
5. Turn on **Duck** to keep the repeats down while the source plays.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Stereo, Ping-pong, Mono | Stereo | Ping-pong alternates repeats between the sides |
| Sync | `sync` | Free, Beat | Beat | Shared Sync stage |
| Time | `time_beats` | 1/32 to 2/1, with dotted and triplet | 1/4 | Beat mode |
| Time | `time_ms` | 1 to 4000 ms, logarithmic | 375 ms | Free mode |
| Right offset | `offset` | −50 to +50% | 0% | Makes the right time longer or shorter than the left |
| Feedback | `feedback` | 0 to 110% | 35% | Above 100% the repeats grow, and the saturation holds them |
| Low cut | `low_cut` | 20 Hz to 2 kHz, logarithmic | 80 Hz | In the feedback path |
| High cut | `high_cut` | 1 to 20 kHz, logarithmic | 12 kHz | In the feedback path |
| Drive | `drive` | 0 to 24 dB | 0 dB | Saturation in the feedback path (shared Saturation stage) |
| Wow | `wow` | 0 to 100% | 0% | Slow pitch wander of the repeats |
| Flutter | `flutter` | 0 to 100% | 0% | Fast pitch wander |
| Duck | `duck` | 0 to 24 dB | 0 dB | Lowers the repeats while the input is loud |
| Freeze | `freeze` | Off, On | Off | Holds the current repeats indefinitely and takes no new input |
| Mix | `mix` | 0 to 100% | 30% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. Uses the host transport in Beat mode.
- No latency. The dry path is not delayed. The tail lasts while the feedback rings, and is
  reported as `tailFrames` for the longest setting.

## How it works

```
in L/R ─┬──────────────────────────────────────────────────────────── dry ─┐
        └→ + → delay line (fractional, modulated) ──┬────────────────────── wet ┴→ mix → output
           ↑                                        │
           └── duck ← saturation ← low cut, high cut ┘ (crossed over in Ping-pong)
```

A time change glides the read head (tape-like), or crossfades between two heads when the
change is large, so it never clicks.

## Editor

None needed: the generated panel. Later, a tap-tempo button and a view of the repeats.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Fractional delay, modulatable | `delay` | to write |
| SVF for the feedback filters | `svf` | to write |
| LFO (wow, flutter) | `lfo` | to write |
| Saturation and Oversampling stages | `stage` | to write |
| Sync stage, transport clock | `stage`, `clock` | to write |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Mix 0 is bit-transparent.
- An impulse returns at exactly Time, and then every Time, with each repeat at Feedback times
  the last (filters flat, Drive 0).
- At 120 BPM, a 1/4 time is 24000 frames ±1.
- Feedback 110% with Drive above 0 stays bounded below +6 dBFS for 60 s.
- Changing Time during playback produces no sample step larger than the signal's own.
- Freeze holds the buffer's RMS within 0.5 dB for 30 s.

### Reference

`~/github/downspout/plugins/loopdelay`, for timing and transport sync. Its looper mode is in
the Deferred list in `docs/plugins.md`.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Two time ports, `time_beats` and `time_ms`, with `sync` choosing between them. This is the pattern the Sync stage will define for every synced plugin: `sync`, then a beats port and a free port.
