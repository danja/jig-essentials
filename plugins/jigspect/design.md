# JigSpect: Spectrum Analyser

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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

The spectrum, the overlay and the peak line over a labelled frequency and level grid. Moving
the pointer, or the arrow keys, Page Up and Page Down, Home and End, reads the frequency,
nearest note and the levels out as text. A button clears the peaks. It does not yet share a
component with JigEQ's spectrum drawing; that lift waits for a third user.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| FFT | `fft` | complex exists; a real FFT was not needed |
| Display spectrum (log bands) | `spectrum` | exists |
| Slope compensation | in the plugin | a dB offset per band, 3 lines |
| Key | `stage::Key` | exists |
| Spectrum view component | `ui/view.js` | written here, not yet shared with JigEQ's |

The number of readings is fixed by `plugin.js`, so the band count is fixed: 128 bands for
the main signal and 128 for the key, 256 readings in all (`MAX_READINGS` in the crate is now 256).
Peak hold is drawn by the editor.

### Tests and specifications

- The audio is bit-transparent.
- A full-scale sine reads 0 dB ±0.5 dB at its band (±1 band), at every resolution, when it is at the centre of an FFT bin. Between bins a Hann window loses up to 1.4 dB (scalloping), as in every analyser of this kind.
- Slope tilts about 1 kHz by exactly its figure per octave: 1 kHz and 8 kHz sines at Slope 3 differ by 9 dB ±1. (The pink-noise test was dropped: each band shows its strongest bin, as JigEQ's does, so noise reads higher in the wider upper bands and cannot be flat to ±1.5 dB. The tilt is the same either way.)
- Averaging 90% leaves a trace about 20 dB up one reading after the sound stops, where 0% has fallen to the floor; Channel picks Left, Right, Mid or Side, with the other channel's sound absent from it.
- The overlay shows only the key, and is empty (at the floor) when no key is connected. The audio is bit-transparent with or without it.
- The editor's frequency axis matches the module's band centres: a sine at the editor's centre for five bands is loudest in that band ±1 (`tests/jigspect.test.js`, which also holds the formula to the source).

### Reference

- `~/github/downspout/plugins/scope`, for the analyser and its ballistics.
- JigEQ's spectrum.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Peak hold is computed in the editor from the readings, not in the module. There are two traces (main and key) of 128 bands each, so 256 readings. `MAX_READINGS` in the crate goes from 128 to 256. At ten snapshots a second that is about 10 KB/s, which is negligible.
- Averaging is applied in the module, to the dB readings, once per reading: the host's
  reading rate (about ten a second) sets how long it takes. At 100% each reading keeps 92% of
  the last. The first reading after start, or after the sidechain connects, is not smoothed.
- Resolution only changes the FFT size (2048 to 16384); the spectrum always keeps a 16384
  ring so a change is immediate.
- Mid and Side are (L+R)/2 and (L−R)/2; Sum is the same as Mid.
- The editor draws the sidechain as a line, not a shape, and treats any value under −119 dB as
  absent so a missing sidechain draws nothing.
