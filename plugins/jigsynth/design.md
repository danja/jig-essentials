# JigSynth: Subtractive Synth

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

A polyphonic synthesiser in the classic subtractive layout: two oscillators, a sub and
noise, into a resonant filter, shaped by envelopes and LFOs. It covers basses, leads, pads,
plucks and keys. It is also expressive with MPE controllers.

## Quick start

1. Play it from a keyboard: the default is a simple saw pad.
2. Lower **Cutoff** and raise **Resonance** to shape the tone.
3. Use **Filter envelope** amount and **Decay** for plucks.
4. Raise **Unison** for width, and **Glide** for legato slides.

## Controls

Grouped as they appear:

| Group | Controls (symbol) |
|---|---|
| Oscillator 1 | `osc1_wave` (Saw, Square, Triangle, Sine, Pulse), `osc1_octave` (−2 to +2), `osc1_pw` (pulse width) |
| Oscillator 2 | `osc2_wave`, `osc2_octave`, `osc2_detune` (−100 to +100 cents), `osc2_level`, `osc2_sync` (Off, On) |
| Sub and noise | `sub_level`, `noise_level` |
| Filter | `filter_model` (Ladder, SVF low-pass, SVF band-pass, SVF high-pass), `cutoff`, `resonance`, `drive`, `key_track` (0 to 100%), `filter_env` (−4 to +4 octaves) |
| Amp envelope | `amp_attack`, `amp_decay`, `amp_sustain`, `amp_release` (times in ms; decay and release are the time to fall by 60 dB) |
| Filter envelope | `flt_attack`, `flt_decay`, `flt_sustain`, `flt_release` |
| LFO 1 and 2 | `lfo<n>_shape`, `lfo<n>_rate` (0.05 to 20 Hz), `lfo<n>_sync` (Free, 1 bar, 1/2, 1/4, 1/8, 1/16: locked to the host tempo while the transport plays) |
| Matrix | 4 slots: `mod<n>_source` (None, LFO 1, LFO 2, Filter envelope, Velocity, Mod wheel, Pressure, Slide), `mod<n>_dest` (Pitch, Osc 2 pitch, Pulse width, Cutoff, Resonance, Level, Pan), `mod<n>_amount` |
| Voices | `voices` (1 to 16), `unison` (1 to 4), `unison_detune`, `glide` (0 to 2000 ms), `bend_range` (1 to 48 semitones), `mpe` (Off, On) |
| Output | `output` (shared Output stage) |

49 ports in all, each in the editor.

## Inputs, outputs and latency

- MIDI in (notes, velocity, pitch bend, CC 1 modulation, CC 64 sustain, channel pressure, and
  MPE per-note bend, pressure and slide), stereo out. Uses the transport for synced LFOs.
- No latency.

## How it works

```
note → voice → osc 1 + osc 2 + sub + noise (band-limited) → filter (oversampled ladder or SVF)
            → amp envelope → pan (unison spread) → sum → output → out L/R
LFOs, envelopes, MIDI and MPE → mod matrix → per-voice destinations
```

## Editor

All 49 settings, in six tabs that follow the sound: Oscillators with their waves drawn, Filter
with its response, Envelopes, LFOs, Modulation and Voices. With a tab focused, the arrow keys move
to the next one. An envelope has a handle for the attack, one for the decay and sustain together,
and one for the release; each can be dragged or moved with the arrow keys, and the same times are
sliders in the host's own panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Band-limited oscillators (polyBLEP; the triangle is the integral of a polyBLEP square) | `osc::Osc` | exists |
| Ladder, SVF | `filter` | exists |
| ADSR | `envelope::Adsr` | exists |
| LFO shapes, transport position | `lfo` | exists |
| Voice allocator, MIDI channel state, RPN bend range | `voice::{Voices, Midi}` | exists. Every instrument uses it |
| Seeded noise | `osc::Noise` | exists |
| Output | `stage` | exists |


### Tests and specifications

- Note 69 plays 440 Hz ±1 cent on every waveform.
- Aliasing: polyBLEP only goes so far. With frequencies on a window's bins (so aliases are not on harmonics), the strongest alias of a saw is 43 dB down at 4 kHz and 34 dB down at 1 kHz, against 28 dB for a naive saw; the square's at 4 kHz is over 100 dB down, the triangle's lower again. The filter masks most of the rest in use. The test is in `osc.rs`.
- Envelope times measure: attack is a line (half way at half the time, within 6%); release is 60 dB in its time (30 dB down at half, within 3 dB). Pitch: octave, bend (±2 and ±12), mod wheel to pitch, osc 2 detune beating at the expected rate.
- Velocity scales the level in proportion. The filter: 40 dB of cut at 4 octaves below, the envelope's sweep closing, key tracking at 100% keeps the same harmonic as loud an octave up, all four models sound and resonance rings. The LFO to cutoff moves the brightness over 3 to 1. Osc sync makes the output repeat at osc 1's period (correlation over 0.99, against under 0.9 without).
- Voices V: the (V+1)th note steals and the voice count stays at V, the largest step in the output within 3x its normal; the pedal holds notes until it lifts, and All notes off lets go. Glide arrives at the new pitch and starts near the old one.
- Unison: one voice is exactly centred; four spread and are decorrelated (correlation under 0.9).
- MPE per-note bend moves only its own voice: bent up a whole octave it plays an octave up while the other does not, and returns when the bend does.
- Silence after the release, with no denormal stall; the voice count reads 0 and the voice is free.
- The defaults peak below 1 for a single note; every port at its maximum with 16 notes held is finite and does not pass 1; every port at its minimum is finite.

### Reference

- `~/github/downspout/plugins/floozy`, a polyphonic synth.
- `~/github/downspout/plugins/strata`, a band-limited wavetable synth.
- `pulse` in Jiggy, a minimal synth.

### Decisions (2026-12-20)

- The output is soft-limited: transparent below 0.8, bending to 1 above, so a dense chord at the maximum cannot clip. A voice is scaled by 0.18 so ordinary playing sits in the transparent part.
- Pitch, the cutoff and the matrix are worked out every 16 frames per voice. The oscillators, filters and envelopes run every frame. A 16-frame step is 0.33 ms, under what is heard as a staircase on a cutoff or pitch sweep.
- Each unison copy is panned across the field at ±0.8 and the pan is equal power, normalised by the square root of the number of copies; the filter is stereo (one per side per voice).
- Notes without MPE take their bend, pressure and mod wheel from the channel they arrive on, so a keyboard on any channel works; the bend range is the Bend range port unless the channel sets RPN 0. With MPE on, a member channel (any but channel 1) bends ±48 semitones itself, and channel 1 adds its bend with the Bend range.
- Glide goes from the last note started, not from a held note, and is exponential, reaching 98% in the time set.
- The oscillators are not oversampled: see Tests, Aliasing. Hard sync is naive, which is how analogue sync sounds anyway.
- LFO phase is shared by all voices (not retriggered per note). A per-voice LFO with delay is a later addition.
- The laid-out editor came on 2026-12-23. Its filter curve is `curves.synthFilter` and its waves `curves.oscValue`, held against the module by `tests/jigsynth.test.js`.
