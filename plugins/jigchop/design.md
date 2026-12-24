# JigChop: Beat Chopper

> **Status: built (2026-12-24).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Takes a drum break apart and plays it back in another order, in time with the song. It hears which slices are kicks, snares, ghost
notes and hats, so a style can be asked for in musical terms: where the backbeat goes, how busy, how broken up. The editor shows
where it is in the break and what is coming, as it plays. Every setting of the style is an ordinary control, so it can be automated,
or changed by an agent working through the host while the song runs.

## Quick start

1. Press Play. The break it comes with is chopped lightly, in the song's own tempo.
2. In the editor, press one of the **Start from** styles, then move **Density**, **Shuffle** and **Stutter**. A change is heard from
   the next bar.
3. Change **Seed** for another pattern in the same style. The same number always gives the same pattern.
4. Load a break of your own with the host's file chooser. If it is not cut where you want, open the **Slices** tab and drag a line.
5. To write the pattern yourself, set **Plays** to Written and type it, or start from the bar being played, which the editor shows as
   text.
6. To ask an agent, connect one to the host (Jiggy has a bridge for this) and say what you want: "half-time, sparse, a few reversed
   hits". It sets the same controls, and what each is told about them is in the profile.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Plays | `source` | Style, Written, Keys only | Style | What orders the slices while the song plays. Style makes patterns from the controls below; Written plays the pattern text; Keys only waits for MIDI, from C3 for the first slice |
| Backbeat | `backbeat` | As played, On 2 and 4, Half-time, Jungle, Free | As played | Style: where the main snares go. They, and the first beat of the bar, are then safe from Shuffle, Gaps and Reverse. Half-time has one, on beat 3; Jungle pushes them off the beat over four bars; Free protects nothing |
| Density | `density` | 0 to 100% | 50% | Style: how busy. 50% has the hits of the break itself. Below that the least important go first, down to the backbeat; above it ghost notes, hats and kicks fill the empty steps |
| Shuffle | `shuffle` | 0 to 100% | 20% | Style: how often a hit is swapped for another slice |
| Stutter | `stutter` | 0 to 100% | 0% | Style: how often a slice is repeated fast within its step. It happens more towards the end of each bar |
| Gaps | `gaps` | 0 to 100% | 0% | Style: how often a step is cut to silence |
| Reverse | `reverse` | 0 to 100% | 0% | Style: how often a slice is played backwards |
| Fill every | `fill` | Off, 1 bar, 2 bars, 4 bars, 8 bars | 4 bars | Style: a snare roll on the last beat of every so many bars |
| Repeats after | `repeat` | 1 bar, 2 bars, 4 bars, 8 bars, Never | 4 bars | Style: the length of the phrase, after which the same choices come round again |
| Seed | `seed` | 0 to 9999 | 1 | Another number gives another pattern in the same style. The same number always gives the same one |
| Groove | `groove` | 0 to 100% | 60% | How much of the drummer's own timing is kept. At 0 every hit is on the grid |
| Swing | `swing` | 0 to 60% | 0% | Delays every second sixteenth, by up to this much of one. It adds to Groove |
| Dynamics | `dynamics` | 0 to 100% | 100% | How much quieter the quiet hits are. At 0 every slice plays at the level it was recorded |
| Slice length | `gate` | 5 to 100% | 100% | How much of each slice is played. Shorter is tighter and drier |
| Pitch | `pitch` | −12 to 12 semitones | 0 semitones | Speeds slices up or down like a record. A few semitones up is classic jungle |
| Slices by | `slice_mode` | Transients, Grid | Transients | Cut at the break's hits, or into equal parts. Slices changed by hand stay as they are until they are set back to automatic |
| Sensitivity | `sensitivity` | 0 to 100% | 65% | Transients: more finds quieter hits |
| Grid | `grid` | 4, 8, 16, 32 | 16 | Grid: how many equal slices |
| Break length | `length` | Auto, 2 beats, 1 bar, 2 bars, 4 bars, 8 bars | Auto | How long the recording is in music, which says where its hits fall. Auto takes the length that makes it 80 to 160 BPM |
| Output | `output` | −24 to 24 dB | −6 dB | Shared Output stage |

A change to Plays, to any control that is for Style, or to the text waits for the next bar. Groove, Swing, Dynamics, Slice length,
Pitch and Output are heard at once.

## Writing a pattern

One word for each sixteenth. `|`, commas and spaces separate words and `#` starts a comment.

| Word | What it plays |
|---|---|
| `.` | Nothing new: the last slice runs on |
| `x` | Silence |
| `7` | Slice 7 |
| `k` `s` `g` `h` | A kick, a snare, a ghost note or a hat. `k2` is the second kick |
| `s*3` | The slice three times within the step (1 to 8) |
| `s-` `s--` | Quieter, much quieter |
| `sr` | Backwards |

For example `k . h k- | s . h . | k k . h | s*3 . sr .` is one bar. A pattern is up to 512 words, and comes round again when it ends.
A text with a mistake is refused whole, the last good one goes on playing, and the editor says which word is wrong.

## Inputs, outputs and latency

- MIDI in, stereo out. Keys from C3 (48) play the slices in order, in every mode.
- Two `jig:asset`s, saved with the project: the break (WAV, mono or stereo, up to 30 s at 48 kHz and 12 MB) and the pattern (text, up
  to 4000 bytes).
- It needs the host's transport. With the song stopped it is silent but for the keys.
- No latency.

## How it works

```
break → WAV decode → resample → cut (transients, grid or by hand) → name each slice → place on sixteenths
style controls + seed + bar  ┐
pattern text                 ┴→ one bar of steps → waits for the bar line → slice voices → output
```

Each choice is worked out from the seed, the bar within the phrase and the step, and from nothing that happened before. So a jump, a
loop and an offline render all agree with what was heard live.

## Editor

The break's waveform, with a line at each slice and a colour for each kind, and a marker that moves with the sound. Below it are the
slice sounding, the next ones coming, and the bar as sixteen steps. The controls are in four tabs: Style, Tricks, Timing and Slices.
In Slices a line is dragged, or moved with the arrow keys; a slice can be split, joined to the one before, or given another
name; and one button goes back to automatic.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| WAV parser and resampler | `wav` | exists |
| Cutting at transients or on a grid, and by hand | `slice::Cut` | shared with JigSampler |
| Following the song | `clock::Follow` | exists |
| Naming slices, their place in the bar, the break's length | `src/kit.rs` | in the plugin |
| Pattern text | `src/pattern.rs` | in the plugin |
| Style to steps | `src/style.rs` | in the plugin |
| Output | `Output` | exists |

### Tests and specifications

- The shipped break is cut at its hits and they are named; hats are told from drums; it is the same at 44.1, 48 and 96 kHz.
- With every effect at zero and Backbeat as played, the break plays as it was. Blocks, jumps and loops do not change the result.
- Each Backbeat puts the snares where it says and nothing takes them away. Density runs from the backbeat alone to a full bar. Shuffle,
  Stutter, Gaps and Reverse are absent at 0 and common at 100. A fill ends every so many bars.
- A change of style or text is not heard before the bar line. A bad text is refused whole, with the number of the word.
- At Groove 0 the drum itself, and not a rattle before it, is on the grid.
- Slices changed by hand are kept, saved and restored; bad messages, state and files are refused and the last good ones kept.
- In Node: the editor's drag, keys, text and tabs, and the processor's messages.

### Reference

- `~/github/downspout/plugins/campione`, a multi-zone sampler whose requests ask for beat slicing. JigChop takes the idea, not the code.

### Decisions

- **No agent inside.** A plugin cannot hold an MCP server: it has no network and no way to be addressed. The host has the tools, so what
  the plugin owes an agent is controls that mean something musical, a comment on each and readings that say what is playing.
- **The bar is the unit of change.** An agent, or a person, can change several controls one after another and they arrive together.
- **It plays the song's sixteenths.** A break recorded at another tempo is not stretched; its slices are placed on the grid, and Pitch
  makes them shorter or longer.
- **Labels come from 50 ms of energy,** not the loudest instant, which varied with the sample rate.
- Not built: time-stretch, triplet grids, more than one break at once, a separate output for each kind of slice.

### Credits

`default.wav` is "133BPM BREAKBEAT (Live Acoustic Kit) Loop 01" by djericmark, <https://freesound.org/s/724939/>, CC0 1.0, decoded
from Freesound's 192 kbps preview and mixed to mono. `default.txt` was written for it.
