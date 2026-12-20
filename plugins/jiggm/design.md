# JigGM: General MIDI Instruments

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Plays any standard MIDI file or keyboard part with every General MIDI sound: all 128
programs on fifteen channels, plus the drum kit on channel 10. It is the quickest way to
hear a whole arrangement, and a sketchpad before choosing dedicated instruments.

## Quick start

1. Send MIDI to it. Each channel plays the program its MIDI Program Change selects, and
   channel 10 plays drums.
2. Without program changes, every channel plays Acoustic Grand Piano.
3. It starts with a small built-in set of synthesised sounds. For realistic sounds, load an
   SF2 bank with the host's file chooser.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Volume | `output` | −24 to +24 dB | 0 dB | Shared Output stage |
| Polyphony | `polyphony` | 16, 32, 64, 128 voices | 64 | The most notes sounding at once. Older notes are released first |
| Reverb | `reverb` | 0 to 100% | 30% | Scales each channel's GM reverb send (CC 91) |
| Chorus | `chorus` | 0 to 100% | 30% | Scales each channel's GM chorus send (CC 93) |
| Tuning | `tuning` | 415 to 466 Hz | 440 Hz | Pitch of A4 |

Everything else is controlled from MIDI, as General MIDI defines: Program Change, volume
(CC 7), expression (CC 11), pan (CC 10), sustain (CC 64), modulation (CC 1), pitch bend and
its range (RPN 0), and Reset All Controllers.

## Inputs, outputs and latency

- MIDI in, stereo out. No audio in. No latency.
- The bank is a `jig:asset` (`.sf2`), and is saved with the project.

## How it works

```
MIDI → per-channel state (program, controllers, bend) → voice allocator
     → sample playback (interpolated, looped) → per-voice filter and envelopes (SF2 generators)
     → pan → sum → reverb and chorus sends → output → out L/R
```

## Editor

None at first: the generated panel. Later, a channel list showing each channel's program and
activity.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Voice allocator | `voice` | to write; every instrument uses it |
| MIDI channel state (controllers, RPN, bend) | `midi` | to write |
| Sample playback with interpolation and loop crossfade | `sample` | to write |
| SF2 parser (RIFF, presets, instruments, zones, generators) | new `sf2` module | to write |
| SVF (SF2 filter) | `svf` | to write |
| ADSR / DAHDSR | `envelope` | to write |
| A simple reverb and chorus | `reverb`, `delay`, `lfo` | to write (shared with JigVerb and JigMod) |
| Output | `stage` | exists |

The bank's memory is preallocated for the largest bank the plugin accepts. Parsing happens in
`asset_loaded`, which must not allocate.

### Tests and specifications

- A note-on produces sound within one block. A note-off releases it.
- Program Change switches the channel's sound. Channel 10 plays the drum map.
- Polyphony P: the (P+1)th note steals the oldest voice without a click (a fade of 5 ms or
  more).
- Pitch: note 69 at Tuning 440 measures 440 Hz ±1 cent, for a test bank with a sine sample.
- Sustain (CC 64) holds notes past note-off.
- A malformed SF2 is refused, and the previous bank keeps playing.

### Reference

- `~/github/downspout/plugins/fontana`, an SF2/SF3 player.
- `mop` in JigDAW, OPL3 FM General MIDI.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No bank ships in the first version. A built-in fallback, a small synthesised set with one simple voice for each of the 16 GM families plus a synthesised drum map, is built at init. The plugin makes sound with no file, and `check-plugin` can render it. Loading an SF2 replaces it.
- A redistributable bank stays a decision for later (see Decisions in `docs/plugins.md`). FluidR3_GM is reported to be MIT-licensed, but that must be checked, and at about 140 MB it is a download to suggest rather than a default to ship.
- SF2 only. SF3 needs a Vorbis decoder in the module, which waits until someone asks for it.
