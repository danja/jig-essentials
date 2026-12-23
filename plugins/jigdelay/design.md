# JigDelay: Delay

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

Echoes, from a tight slapback to long, filtered, wandering repeats. It is clean by default.
Turn up its feedback filters, saturation and modulation and it becomes a tape or analogue
delay. Times follow the song's tempo or are set freely, and changing them never clicks.

## Quick start

1. With **Sync** on, choose a **Time** such as 1/8 dotted.
2. Set **Feedback** for how many repeats you want: 30% is a few, 80% is many.
3. On an insert set **Mix** to 20 to 30%, or on a send set it to 100%.
4. For different rhythms on the two sides, set **Right timing** to Beat and choose a **Right time**. Free lets you set the right time in milliseconds even when the left follows the beat.
5. Lower **High cut** to make each repeat darker than the last. Raise **Drive** and
   **Wow** for tape character.
5. Turn on **Duck** to keep the repeats down while the source plays.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Stereo, Ping-pong, Mono | Stereo | Ping-pong alternates repeats between the sides |
| Sync | `sync` | Free, Beat | Beat | Shared Sync stage |
| Time | `time_beats` | 1/32 to 2/1 (15 choices, with dotted and triplet) | 1/4 | Beat mode |
| Time | `time_ms` | 1 to 4000 ms, logarithmic | 375 ms | Free mode |
| Right offset | `offset` | −50 to +50% | 0% | Changes the right time in Offset mode |
| Right timing | `right_mode` | Offset, Free, Beat | Offset | Choose how the right line is timed |
| Right time | `right_ms` | 1 to 4000 ms | 375 ms | Free right timing |
| Right time | `right_beats` | Same 15 note values as Time | 1/4 | Beat right timing |
| Feedback | `feedback` | 0 to 110% | 35% | Above 100% the repeats grow, and the saturation holds them |
| Low cut | `low_cut` | 20 Hz to 2 kHz, logarithmic | 80 Hz | In the feedback path. At 20 Hz it is off |
| High cut | `high_cut` | 1 to 20 kHz, logarithmic | 12 kHz | In the feedback path. At 20 kHz it is off |
| Drive | `drive` | 0 to 24 dB | 0 dB | Saturation in the feedback path |
| Oversampling | `oversampling` | Off, 2x, 4x, 8x | 4x | Reduces aliases from Drive |
| Wow | `wow` | 0 to 100% | 0% | Slow pitch wander of the repeats |
| Flutter | `flutter` | 0 to 100% | 0% | Fast pitch wander |
| Duck | `duck` | 0 to 24 dB | 0 dB | Lowers the repeats while the input is loud |
| Freeze | `freeze` | Off, On | Off | Holds the current repeats indefinitely and takes no new input |
| Mix | `mix` | 0 to 100% | 30% | Shared Mix stage, with its own default. 0 is the dry signal; 100 is the repeats alone |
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

A time change glides the read position (tape-like) at no more than half a sample per sample,
so the pitch bends by at most a half while it moves and the line is never read backwards. A
large change therefore takes a while: 100 ms to 250 ms takes about 0.3 s. The drive normalises
(tanh(gv) / tanh(g)), so a full-scale repeat stays full scale and quiet ones are raised, which
makes the tails dense. A loop that is hotter than 2 is flattened towards 3 by a soft limiter,
so 110% feedback cannot run away with Drive at zero either.

Drive reads the feedback line early by the delay of the oversampling filters. This keeps
the audible echoes in time. When the line is too short for that advance, Drive blends
back to base rate over four samples of delay length. At 8x this affects delays shorter
than about 0.95 ms at 48 kHz, including very short offsets and modulation. At 96 kHz
the fixed buffer limits each line to about 2.73 seconds.

## Editor

The repeats in time, the left channel's above the line and the right's below, each as tall as it
is loud over 48 dB, with a sentence and the two times as text. The times are those the module is
using, so a beat time follows the host's tempo. What changes each repeat (the cuts, Drive, Duck,
Wow and Flutter) is not drawn.

**Tap** sets the time from two or more taps, by pointer, Enter or Space: it averages the last
eight, starts again after a gap of over 4 seconds or one that is out of time with the rest, and
sets Sync to Free and Time (ms). A right channel with its own timing is left alone.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Fractional delay, modulatable | `delay::FractionalDelay` | built here (cubic Hermite); JigMod, JigPitch and JigVerb reuse it |
| Feedback filters | two `Biquad`s (12 dB/oct) | exist |
| LFO (wow, flutter) | sines in the plugin | a shared `lfo` waits for JigMod |
| Saturation | in the plugin (tanh) | shared `Oversampler` up to 8x with an earlier feedback tap |
| Sync | in the plugin | beats per second from the transport, kept at 120 BPM without one; a shared stage waits for the next synced plugin |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Mix 0 is bit-transparent.
- Bounded by tests below, as written: each is in `plugins/jigdelay/src/tests.rs`.
- An impulse returns at exactly Time (±1 frame), and then every Time, with each repeat at
  Feedback times the last (filters flat, Drive 0); also in Ping-pong, which alternates sides.
- At 120 BPM, a 1/4 time is 24000 frames ±1.
- With a 10 kHz tone and 9 dB of Drive, oversampling cuts the 18 kHz alias by at least 20 dB relative to the fundamental on the second echo.
- Feedback 110% with Drive above 0 stays bounded for 5 s and keeps ringing.
- Changing Time during playback produces no sample step larger than the signal's own.
- Freeze holds the buffer's RMS within 20% for 2 s, and takes no new input. The longer
  figure of the plan was not run.
- The repeats the editor draws are the module's impulse response, in time within 0.05 ms and in
  level within 0.01, in all three modes (`tests/jigdelay.test.js`).
- Right offset, the feedback filters, Duck, Wow and Flutter each do what they say. The same
  output in blocks of 1, 37, 100 and 7 as in 128.

### Reference

`~/github/downspout/plugins/loopdelay`, for timing and transport sync. Its looper mode is in
the Deferred list in `docs/plugins.md`.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Tap (2026-12-22) lives in the editor and sets the port, so what was tapped is saved and shown
  like any other setting. There is no tap port: a module cannot change its own parameters.
- Two time ports, `time_beats` and `time_ms`, with `sync` choosing between them. This is the pattern the Sync stage will define for every synced plugin: `sync`, then a beats port and a free port.
