# JigDenoise: Noise Reducer

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

Removes steady background noise (hiss, hum, air conditioning, fan noise) from speech and
music, by learning what the noise sounds like and lowering it wherever it dominates. It is not
a gate: it works during the notes as well as between them.

## Quick start

1. Find a stretch of the recording with only noise in it, and play it.
2. Press **Learn**. JigDenoise listens for two seconds and stores the noise profile, which
   is saved with the project.
3. Raise **Reduction** until the noise is low enough. 12 dB is a gentle start.
4. Turn on **Residual** to hear only what is being removed. If you hear the voice or
   instrument in it, lower Reduction or raise **Smoothing**.
5. For noise that changes over time, set **Profile** to Adaptive instead of learning one.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Learn | `learn` | trigger | | Captures the noise profile over the next 2 s |
| Profile | `profile` | Learned, Adaptive | Adaptive | Adaptive tracks the noise floor continuously |
| Reduction | `reduction` | 0 to 40 dB | 12 dB | The most any frequency is lowered |
| Threshold | `threshold` | −10 to +20 dB | 6 dB | How far above the noise profile a component must be to be kept |
| Smoothing | `smoothing` | 0 to 100% | 50% | Smoothing over time and frequency. More avoids "musical noise" but softens detail |
| Residual | `residual` | Off, On | Off | Plays what is removed instead of what is kept |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. One gain curve serves both channels.
- Latency: 2047 frames (43 ms at 48 kHz), reported.

## How it works

```
in L+R/2 → STFT (2048, hop 512, Hann) → noise estimate (learned, or minimum statistics)
       → Wiener gain on the excess over Threshold, floored at −Reduction
       → smoothed over frequency, then over time (slow down, quick up) → one gain per bin
in L, in R → each its own STFT → times the gain → inverse STFT → out L, out R
```

## Editor

The input's spectrum in 64 log-spaced bands, the noise it is compared with drawn as a line, and
the reduction shaded between the input and what is left. Arrow keys (or pointing) read one band out
as text: its frequency, signal, noise and reduction. Learning progress is text too.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| FFT | `fft` | exists |
| STFT with overlap-add, reported latency | `stft::Stft` | exists. Three run in step: one on the mono sum makes the gain; one per channel applies it |
| Minimum-statistics noise tracker | in the plugin | a simplified Martin: smoothed power, the minimum of 8 sub-windows of 20 frames, times a fixed bias of 2 |
| Display spectrum | `spectrum` | exists |
| Output | `stage::Output` | exists |

`learn` is a trigger port (contract section 5.6), like JigMeter's reset. The learned profile is saved with `save_state` (`state: true` in plugin.js; 1,025 bins, version 1, the sample rate).

### Tests and specifications

- Reduction 0 dB passes audio after the latency to within 3e-5 (a null of about −90 dB).
- White noise at −40 dBFS, learned: the same kind of noise falls by over 18 dB at Reduction 20. With a sine at −10 dBFS added the sine changes by under 0.5 dB and the noise beside it falls over 12 dB.
- Adaptive: with a tone on for a third of every second over steady noise, the noise in the gaps falls over 10 dB after seven seconds, and the tone keeps to within 1.5 dB.
- The saved profile restores to the same numbers and removes the noise as before; state of another version, another sample rate, cut short, empty or holding NaN is refused.
- Learned, with nothing learned, passes the sound.
- Residual plus output equals the delayed input.
- The reported latency is true (the impulse comes out at 2047).
- No NaN or denormal stall on silence or full-scale noise, or on a NaN input; learning progress is read out.

### Reference

There is no downspout reference. The plan follows these:

- Ephraim–Malah (1984), or a decision-directed Wiener gain, with temporal smoothing.
- Martin (2001), "Noise power spectral density estimation based on optimal smoothing and
  minimum statistics", for Adaptive.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Learn listens for a fixed 2 s from when it is pressed. Pressing it again during learning restarts the 2 s. No port for the time.
- The learned profile is plugin state, so a saved project keeps it. The crate gained that hook: `Plugin::save_state` and `load_state` over a fixed 8192-byte buffer, switched on by `state: true` in plugin.js; the processor returns it under the key `state` and gives it back at init. JigDenoise is its first user.
- Defaults are not taken from easyeffects-presets. Revisit when JigVoc is built.
- Learn uses the mean power over 2 s (about 187 frames), not the minimum, so the profile is the noise's average, which the Wiener gain wants.
- Threshold multiplies the noise: at 6 dB the noise must be four times the profile's power before it is called signal. Hence the learned noise falls by the full Reduction.
- One gain from the mono sum serves both channels, so the stereo image stays put, at the cost that a sound in only one channel is treated by what the sum hears.
- Adaptive is a simplified minimum-statistics tracker, not Martin's full one: no optimal smoothing, a fixed bias. It follows noise that changes over seconds, and reads an always-on tone as noise after about eight sub-windows (3 s), which is why Learned exists.
- The profile is not used at another sample rate (its bins would be other frequencies); the user learns again.
