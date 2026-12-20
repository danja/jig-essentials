# JigSpect: Spectrum Analyser

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Shows the frequency content of a signal as it plays, so you can see what you are hearing:
which frequencies are building up, where a resonance is, how two tracks overlap. A second
signal on the sidechain can be overlaid for comparison. Audio passes through untouched.

## Quick start

1. Insert it anywhere. It does not change the sound.
2. Set **Slope** to 4.5 dB/oct, so a balanced mix reads roughly flat.
3. Turn on **Peak hold** to catch momentary peaks.
4. To compare two tracks, send the second to the sidechain input. It is drawn in a second
   colour.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Resolution | `resolution` | 2048, 4096, 8192, 16384 | 8192 | FFT size: more is finer in frequency, slower in time |
| Averaging | `averaging` | 0 to 100% | 50% | Smoothing over time |
| Slope | `slope` | 0 to 6 dB/oct | 4.5 | Tilts the display about 1 kHz |
| Range | `range` | 60, 90, 120 dB | 90 dB | Height of the display |
| Peak hold | `peak_hold` | Off, On | On | |
| Channel | `channel` | Sum, Left, Right, Mid, Side | Sum | |

Every control changes only the display.

## Inputs, outputs and latency

- Stereo in, stereo out, bit-transparent, and a stereo sidechain for the overlay.
- No latency.

## How it works

```
in L/R ──────────────────────────────── out L/R (untouched)
   └→ channel select → windowed FFT (Hann) → bands, log-spaced → averaging, slope, peak → readings
key L/R → same → overlay readings
```

## Editor

The spectrum, the overlay and the peak line over a labelled frequency and level grid.
It shares JigEQ's spectrum drawing. Moving the pointer shows the frequency, nearest note and
level as text, and the same reading is available from the keyboard.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| FFT, real FFT | `fft` | complex exists; real to write |
| Display spectrum (log bands) | `spectrum` | exists |
| Tilt (slope compensation) | `eq` | to write (with JigTilt) |
| Key | `stage::Key` | exists |
| Spectrum view component | `ui/` | exists in JigEQ's view; lift into `ui/` |

The number of readings is fixed by `plugin.js`, so the band count is fixed: 128 bands for
the main signal and 128 for the key, 256 readings in all. Peak hold is drawn by the editor.

### Tests and specifications

- The audio is bit-transparent.
- A full-scale sine reads 0 dB ±0.5 dB at its band, at every resolution.
- Pink noise with Slope 3 dB/oct reads flat within ±1.5 dB from 50 Hz to 15 kHz.
- The overlay shows only the key, and is empty when no key is connected.
- The editor's frequency axis matches the module's band centres (Node test).

### Reference

- `~/github/downspout/plugins/scope`, for the analyser and its ballistics.
- JigEQ's spectrum.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Peak hold is computed in the editor from the readings, not in the module. There are two traces (main and key) of 128 bands each, so 256 readings. `MAX_READINGS` in the crate goes from 128 to 256. At ten snapshots a second that is about 10 KB/s, which is negligible.
