# JigLimit: True-Peak Limiter and Clipper

> **Status: built (2026-12-21).** Everything above "Building notes" is the manual.

## What it is for

The last plugin on a master bus: keeps the true peak under a ceiling so a delivered file
survives conversion to MP3 or AAC without overs. A lookahead gain path catches peaks before
they arrive, an optional oversampled clipper softens the sharpest ones first, and dither
prepares the final 16- or 24-bit export.

## Quick start

1. Set **Lookahead** to 2 ms or more *before* playing: it is the only control that changes
   latency. Set **Ceiling** to −1 dBTP for streaming, or −6 dBTP for some mastering chains.
2. Raise **Drive** until the loudest passages engage the limiter. Drive and Ceiling are the
   level pair: there is no threshold.
3. Set **Release** around 100 ms, or switch on **Auto release** to let transients breathe and
   hold steady peaks down. Shorter fixed release is louder but can distort low notes; longer is
   cleaner but pumps.
4. For a firmer sound, switch on the **Clipper** at Soft and 2x or 4x oversampling. You can
   change the clipper while playing: its latency is padded to the worst case and never moves.
5. Add **Dither** only on the final export, at the delivery word length.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Drive | `drive` | 0 to 24 dB | 0 dB | Gain into the limiter: more drive is more loudness and more limiting |
| Ceiling | `ceiling` | −12 to 0 dBTP | −1 dBTP | Highest true peak let out |
| Release | `release` | 1 to 1000 ms | 100 ms | How fast gain recovers after a peak; not used when Auto release is on |
| Auto release | `auto_release` | Off, On | Off | Program-dependent recovery: 40 ms after a transient, 800 ms under sustained limiting |
| Lookahead | `lookahead` | 1, 2, 3, 5, 10 ms | 2 ms | How early gain starts to fall; the only control that changes latency |
| Link | `link` | 0 to 100% | 100% | 100% gives both channels the same reduction; 0% limits them separately |
| Clipper | `clip_mode` | Off, Soft, Hard | Off | Takes the sharpest peaks before the limiter, using first-order ADAA |
| Clip above ceiling | `clip_level` | 0 to 12 dB | 2 dB | How far above the ceiling the clipper begins; lower clips more |
| Clipper oversampling | `oversampling` | 1x, 2x, 4x | 2x | Higher rates keep the clipper's distortion from folding back |
| Dither | `dither` | Off, 24-bit, 16-bit | Off | TPDF dither and rounding to the delivery word length |
| Noise shaping | `noise_shaping` | Off, On | Off | Moves dither noise up in frequency where it is harder to hear |

At **Lookahead** 2 ms, the reported latency is 140 frames at 48 kHz (lookahead minus one,
plus the 8-frame true-peak detector delay and 37 frames of worst-case clipper padding).
Only Lookahead changes it; the processor reports every change to the host.

## Inputs, outputs and latency

- Stereo in, stereo out, no sidechain, no dry/wet mix: a limiter's wet path is the whole
  signal.
- Latency 140 frames by default (2 ms lookahead), 92 frames at 1 ms and 524 frames at 10 ms.
  Set Lookahead before recording or playing through the plugin; the host compensates it.
- Holds noise driven 24 dB into a −6 dBTP ceiling within 0.05 dBTP.

## How it works

```
in L/R → drive → padding → [1x/2x/4x oversampled ADAA clipper] → 4x true peak
       → lookahead gain (link) → delayed audio × gain → final clamp at ceiling
       → optional TPDF dither with noise shaping → out L/R
```

The detector sees inter-sample peaks, not only samples, by four-times oversampling. The
needed gain is `ceiling / peak` on each channel, pulled together by Link. The lookahead path
ramps that gain down *before* the peak arrives and releases it afterwards with the chosen
time constant; the audio is delayed by exactly the lookahead plus detector delay to meet it.
A final clamp guarantees the sample ceiling as well.

## Editor

Meters with a text value for each: gain reduction per channel, input and output peak, and
held maxima (most reduction, highest input, highest output) with a Clear button, plus
momentary and short-term loudness and a 24-snapshot scrolling gain-reduction history with the
deepest cut in the window as text. No port is controlled from the editor; the host's
generated panel draws them all.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Lookahead gain | `jig_dsp::LookaheadGain` | exists; crossfades between gain paths when lookahead changes, and offers program-dependent auto release |
| True peak detector | `jig_dsp::TruePeak` | exists; 4x, 8 frames of latency |
| Oversampler and ADAA clipper | `jig_dsp::Oversampler`, `Clipper`, `Shape` | exist; 1x, 2x, 4x |
| Link, peak, loudness | `jig_dsp::Link`, `Peak`, `Loudness` | exist |
| Dither | `jig_dsp::Dither` | exists; TPDF, optional noise shaping |
| `held`, `figures` and `gainHistory` components | `ui/components/` | exist; used by this view |

Latency includes the clipper's 4x worst case (37 frames) even when the clipper is off or
running at a lower rate: shorter settings are padded to that length so changing the clipper
never shifts the signal.

### Tests and specifications

In `plugins/jiglimit/src/tests.rs` and `tests/jiglimit.test.js`:

- Below the ceiling the output is a bit-exact delay of the reported latency.
- Noise driven 24 dB into a −6 dBTP ceiling, 12 dB into −1 dBTP and 6 dB into 0 dBTP stays
  within 0.05 dBTP; a full-scale quarter-rate sine whose samples are at −3 dB is reduced by
  its true peak.
- Link shares the reduction; with Link 0 a quiet channel is untouched.
- Every clip mode and oversampling setting stays under the ceiling and reports no latency
  change; only Lookahead changes it, in whole samples.
- Dither stays at the ceiling; with Dither off the final clamp is exact.
- The same output at blocks of 1, 37, 100, 7, 128, 1000 and 727 as in 128; non-finite input
  is silence rather than a stuck gain; stability under extreme settings.
- Auto release recovers faster after a 10 ms transient than after 1 s of sustained limiting,
  while still holding the ceiling.
- The 24-slot history holds the last snapshots oldest first in dB; the editor draws them and
  names the deepest reduction.
- The real processor reports latency on ready and on change, holds its ceiling and posts one
  reused readings snapshot about ten times a second.

### Reference

- `~/github/downspout/plugins/guardian`, for the limiter and clipper stages.
- `docs/latency.md` section 2 in JigDAW, for padding the clipper's worst-case latency.
