# JigSynth: Subtractive Synth

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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
| Amp envelope | `amp_attack`, `amp_decay`, `amp_sustain`, `amp_release` |
| Filter envelope | `flt_attack`, `flt_decay`, `flt_sustain`, `flt_release` |
| LFO 1 and 2 | `lfo<n>_shape`, `lfo<n>_rate`, `lfo<n>_sync` (Free, Beat) |
| Matrix | 4 slots: `mod<n>_source` (LFO 1, LFO 2, Filter env, Velocity, Mod wheel, Pressure, Slide), `mod<n>_dest` (Pitch, Osc 2 pitch, Pulse width, Cutoff, Resonance, Level, Pan), `mod<n>_amount` |
| Voices | `voices` (1 to 16), `unison` (1 to 4), `unison_detune`, `glide` (0 to 2 s), `bend_range` (1 to 48 semitones) |
| Output | `output` (shared Output stage) |

About 50 ports in all.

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

Grouped controls with an envelope view and the oscillator waveforms, all keyboard-operable.
The generated panel works at first, but with 50 ports a laid-out editor is wanted.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Band-limited oscillators (polyBLEP, BLAMP) | `osc` | to write |
| Ladder, SVF | `ladder`, `svf` | to write (JigFilter) |
| ADSR | `envelope` | to write |
| LFO, transport clock | `lfo`, `clock` | to write |
| Voice allocator, MIDI and MPE state | `voice`, `midi` | to write |
| Seeded noise | `random` | to write |
| Output | `stage` | exists |

Build JigFilter first: it proves the filters and the LFO.

### Tests and specifications

- Note 69 plays 440 Hz ±1 cent on every waveform.
- Aliasing: a saw at 4 kHz has every non-harmonic component at least 60 dB down.
- Envelope times measure within 5% of their settings.
- Voices V: the (V+1)th note steals without a click.
- MPE per-note bend moves only its own voice.
- Silence after the release, with no denormal stall.

### Reference

- `~/github/downspout/plugins/floozy`, a polyphonic synth.
- `~/github/downspout/plugins/strata`, a band-limited wavetable synth.
- `pulse` in JigDAW, a minimal synth.
