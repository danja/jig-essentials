# JigMeter: Peak, Loudness and Phase

> **Status: built (2026-12-21).** Everything above "Building notes" is the manual.

## What it is for

Measures what passes through without changing a single sample. It shows true peak per channel,
EBU R128 loudness (momentary, short-term, integrated and range), RMS, and stereo correlation,
so you can deliver to a loudness target and check mono compatibility. It is meant for the
master bus and for checking individual tracks.

## Quick start

1. Insert it at the end of the chain, or on a track you want to check. Audio passes through
   untouched.
2. Choose the **Target** for the delivery: −14 LUFS streaming, −16 podcast, −23 EBU R128 or
   −24 ATSC A/85. The integrated reading says how far the programme is from it.
3. Watch the true peak bars: amber warns above −1 dBTP, red above 0 dBTP.
4. Press **Reset** to start a new measurement (for example at the start of a new song).

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Reset | `reset` | Trigger | — | Restarts integrated loudness, range and the held maximums |
| Target | `target` | −14, −16, −23, −24 LUFS | −14 LUFS | The loudness to measure against; changes the notes, not the audio |

There is no gain, mix or bypass: the generated panel shows only these two controls. The
readings are shown by the plugin's editor, which the host offers alongside the panel.

## Inputs, outputs and latency

- Stereo in, stereo out, bit-transparent, no latency and no sidechain.
- About ten snapshots of readings a second. Each snapshot carries the readings listed below;
  the peaks restart at each snapshot, while the held maxima persist until **Reset**.

## How it works

```
in L/R ───────────────────────────────────────── out L/R (bit-identical)
   ├→ 4x true-peak detector per channel → interval peaks, held max
   ├→ K-weighting → BS.1770-4 gated loudness (momentary, short-term, integrated, range)
   └→ 300 ms exponential RMS and correlation sums → RMS L/R, correlation
```

Loudness follows EBU R128 / ITU-R BS.1770-4 with K-weighting at 48 kHz coefficients and
gated integration; integrated loudness meets EBU Tech 3341 cases 1 to 4 to 0.1 LU and range
meets Tech 3342 cases 1 and 2 to 1 LU. Correlation is −1 for inverted channels and NaN when
there is too little signal to compare.

## Editor

True peak as two bars with text values, plus a text list of integrated, short-term, momentary
and maximum momentary loudness, loudness range, maximum true and sample peak, RMS left/right
and correlation. Each figure has a note when it is against its target, above the peak
ceiling, out of phase or close to mono. No reading is carried by colour alone. Below them is the goniometer
that JigStereo has too, with a sentence that says its shape.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| 4x true-peak detector | `jig_dsp::TruePeak` | exists; ITU-R BS.1770 4x oversampled peak |
| K-weighting and gated loudness | `jig_dsp::Loudness` | exists; fixed-memory histogram |
| Sample pairs for the goniometer | `jig_dsp::Scatter`, `ui/components/goniometer.js` | exist; shared with JigStereo |
| Shared `figures` component | `ui/components/figures.js` | exists; used by this view |

The trigger port follows contract section 5.6: a rising edge is a press, the default first
value and the falling edge are not.

### Tests and specifications

In `plugins/jigmeter/src/lib.rs`, `crates/jig-dsp/src/loudness.rs` and `tests/jigmeter.test.js`:

- Audio is bit-identical to the input at every block size.
- An EBU R128 −23 LUFS reference tone reads −23 LUFS ±0.1; Tech 3341 cases 1 to 4 meet
  0.1 LU integrated, and Tech 3342 cases 1 and 2 meet 1 LU range.
- Inverted channels correlate at −1; silence reads as nothing measured.
- Reset restarts the interval peaks and the maximums, on a press but not on the first value
  or the release.
- The processor posts one reused snapshot object about ten times a second; earlier snapshots
  keep their own values.
- The profile's Target scale points and the editor's target table agree.

### Reference

- `~/github/downspout/plugins/scope`, for the level and phase readings.
- EBU Tech 3341 and 3342, and ITU-R BS.1770-4, for loudness and true peak.
