# JigGM: General MIDI Instruments

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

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
| Polyphony | `polyphony` | 16, 32, 64, 128 voices | 32 | The most voices sounding at once (a note can use several). The oldest is faded out in 5 ms |
| Reverb | `reverb` | 0 to 100% | 30% | Scales each channel's GM reverb send (CC 91; 40 until a channel sets it) |
| Chorus | `chorus` | 0 to 100% | 30% | Scales each channel's GM chorus send (CC 93; 0 until a channel sets it) |
| Tuning | `tuning` | 415 to 466 Hz | 440 Hz | Pitch of A4 (it moves every note, in the bank or not) |

Everything else is controlled from MIDI, as General MIDI defines: Program Change, bank select (CC 0, the MSB), volume (CC 7) and expression (CC 11) with a square law, pan (CC 10), sustain (CC 64), modulation (CC 1, a 5 Hz vibrato of up to half a semitone), pitch bend and its range (RPN 0), the reverb and chorus sends (CC 91, 93), All Sound Off (120), Reset All Controllers (121) and All Notes Off (123).

## Inputs, outputs and latency

- MIDI in, stereo out. No audio in. No latency.
- The bank is a `jig:asset` (`.sf2`, up to 24 MB), and is saved with the project. The plugin ships `default.sf2`, a valid bank with no presets, so the built-in sounds play. A program that a loaded bank lacks plays the built-in sound for it.
- Loading a replacement stops sounding notes. If the module rejects the replacement after writing it into the bank buffer, the processor reinstalls the previous bank from its saved bytes. If a project bank cannot be restored, the processor warns the host and uses the shipped fallback.
- Not understood: SF3, 24-bit sample extensions, modulators, the SoundFont's LFOs and modulation envelope, reverb and chorus send generators (the MIDI controllers set the sends), and sample links (a stereo pair plays as two panned zones, as the format makes them).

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
| Voice allocator | in the plugin | `voice::Voices` holds one voice for a note and a note here can start several (one for each zone), so JigGM keeps its own 160 slots, 128 and the ones fading |
| MIDI channel state (controllers, RPN, bend) | `voice::Midi` | exists; program, bank, pan, sends and pedal are the plugin's |
| Sample playback with interpolation and loop | `sample_voice` in the plugin | 4-point Hermite; a loop wraps by its length (a SoundFont's loops are made to join, so no cross-fade) |
| SF2 parser (RIFF, presets, instruments, zones, generators) | `sf2.rs` in the plugin | reads the records in place, every index checked; generators: sample offsets, loops, root, tuning, scale, pan, attenuation, filter, volume envelope with key scaling, exclusive class, key and velocity ranges, preset offsets |
| SVF (SF2 filter) | `filter::Svf` | exists: a 2-pole low-pass at the bank's cutoff and Q (not modulated) |
| ADSR / DAHDSR | in the plugin | a delay, attack (linear), hold, decay (exponential, 100 dB per the time) to the sustain, release |
| A simple reverb and chorus | `effects.rs` in the plugin | a Schroeder room (8 combs, 4 all-passes a side) and a two-voice chorus; not shared with JigVerb and JigMod, which are better |
| Output | `Output` | exists |

The bank's memory is preallocated for the largest bank the plugin accepts. Parsing happens in
`asset_loaded`, which must not allocate.

### Tests and specifications

- A note plays at its pitch (note 69 at 440 Hz, a fifth, Tuning 432 and a bend of two semitones) within 1 cent (3 for the bend); the note-off lets it go over the bank's release, 50 dB down at half of it (±4).
- Program Change switches the channel's sound (a 440 Hz and a 880 Hz sample, within 1 cent); channel 10 plays the bank-128 preset whatever its program. Zones are chosen by key and velocity range; two layers start two voices; the zone's pan places each; a preset's generators offset the instrument's (an octave and 10 dB) and a global zone applies to all. Attack, decay, sustain, attenuation (200 cB is 20 dB), coarse tune and a low-pass each do what they say.
- Polyphony 16: the 17th voice fades the oldest in 5 ms (it is still there 2 ms on and gone by 12 ms), and the count stays at 16; 128 holds at 128.
- With no bank, all 128 programs and all drum keys 27 to 87 sound, stay under 1, and end; the pipe programs follow the key (within 25 cents; a noisy tone). A program a bank lacks, and the empty `default.sf2`, play the built-in sound.
- Volume (CC 7) and expression (CC 11) at 64 are a quarter of the amplitude; pan (CC 10) at 0 is the left only; the reverb send leaves a tail more than 10 times the size of none, and scales with the port; the chorus send likewise.
- The closed hat cuts off the open hat; a snare plays through its note-off; the real `TimGM6mb.sf2`, if installed, loads (over 100 presets), plays a piano at 440 Hz within 25 cents, and sounds eight programs and the drum kit.
- Sustain (CC 64) holds notes past note-off, and releasing it lets them go.
- A malformed SF2 (not a RIFF, cut short, wrong form type, empty, over 24 MB, a table of the wrong size) is refused; 200 files with three random bytes changed each never crash and never make a sample that is not finite or over 1.

### Reference

- `~/github/downspout/plugins/fontana`, an SF2/SF3 player.
- `mop` in Jiggy, OPL3 FM General MIDI.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No bank ships in the first version. A built-in fallback, a small synthesised set with a simple voice for each of the 128 programs plus a synthesised drum map, is part of the module. The plugin makes sound with no file, and `check-plugin` can render it. Loading an SF2 replaces it.
- A redistributable bank stays a decision for later (see Decisions in `docs/plugins.md`). FluidR3_GM is reported to be MIT-licensed, but that must be checked, and at about 140 MB it is a download to suggest rather than a default to ship.
- SF2 only. SF3 needs a Vorbis decoder in the module, which waits until someone asks for it.
- Built as planned, with these choices. Its sounds are what a SoundFont gives. The built-in sounds are sketches: 128 tones (`programs.rs`, 2026-12-23; there were 16 before) and 40-odd drum voices, from two oscillators, noise and a filter. They say which instrument is meant; they are not for a record. A test holds them within 1.5 dB of one level at middle C, and every pair at least 1.5 dB apart in the shape of their spectrum and envelope.
- The default is 32 voices, not 64: a bank's notes use two or three zones each. Voice for voice the cost is a Hermite read, a filter and an envelope.
- The level: a sample at full scale at velocity 127 sounds at 0.55; the sum goes through the soft limiter used by the other instruments.
- Velocity is the square law the format asks (the amplitude goes as velocity squared), and the attenuation generator is in centibels at face value, without the 0.4 factor some players apply.
- Not built: the channel list editor, SF3, modulators and the bank's LFOs, and a second bank buffer in the module.
