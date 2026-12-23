# JigLoop: Looper

> **Status: built (2026-12-23).** Everything above "Building notes" is the manual.

## What it is for

Records a phrase, repeats it, and layers more on top while it plays. Use it to practise over a
chord sequence, to build a part up alone, or to hold a groove while you try things. It can run
freely, like a pedal, or start and end on the song's bars.

## Quick start

1. Press **Record** and play a phrase.
2. Press the same button where the phrase should start again. The loop closes and plays.
3. Press it again to overdub, and once more to stop overdubbing.
4. **Undo** takes the last overdub away. Press it again to bring it back.
5. To fit a song, set **Sync** to Bar before recording. The button then waits for the bar line, so
   it can be pressed early.

What is recorded is not saved with the project. Record the output to a track to keep it.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Record | `record` | button | | Records, then closes the loop, then starts and stops overdubbing. When stopped, plays and overdubs |
| Play or stop | `play` | button | | Stops the loop, or plays it from its start. While recording, closes the loop and stops |
| Undo | `undo` | button | | Takes away the last overdub, however many times it went round, or brings it back. After Clear, brings the loop back until something new is recorded |
| Clear | `clear` | button | | Empties the looper |
| Sync | `sync` | Free, Beat, Bar | Free | What Record and Play wait for while the song plays |
| Length | `length` | As played, 1, 2, 4, 8, 16 bars | As played | Closes the loop by itself, at the host's tempo |
| Keep | `keep` | 0 to 100% | 100% | How much of the old loop stays under each pass of an overdub. At 0 an overdub replaces it |
| Loop level | `loop_level` | −60 to +6 dB | 0 dB | The loop beside the input. At −60 it is silent |
| Hear input | `monitor` | Off, On | On | Off on a send, where the input is already heard |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

The four buttons are trigger ports, so a host that can map a pedal or a key to a port can map one
to them. Pressing a button again while it waits for a bar calls it off.

## Inputs, outputs and latency

- Stereo in, stereo out. No latency. With no loop the output is the input, bit for bit.
- A loop is up to 60 seconds at 48 kHz, or 30 at 96 kHz. Recording closes by itself when that is
  full, even if Length asks for more.
- A loop recorded with Sync on stops and starts with the song, and moves when the song jumps. It
  keeps its own length if the tempo changes afterwards.

## How it works

```
in L/R ─┬───────────────────────── hear input ─→ + → output → out L/R
        └→ record or overdub → loop → loop level ↑
                                ↑↓ undo
```

The last 5 ms of a loop cross over to the 5 ms played just before it began, so the seam does not
click and the first beat keeps its attack. Overdubs, stops, jumps and undo fade over 5 ms too.
Layers piled past twice full scale are flattened, so an overdub left running cannot grow without
end.

## Editor

One large button that says what it will do next, and the others when there is something for them to
do. Under them are a sentence for what is happening, the loop's waveform with the place it is
playing, and the settings.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Loop, overdub, undo | in the plugin | two stores of 60 s, and a stamp for each frame |
| Song position | `Transport` | the next beat or bar is found by frame, never by block |
| Output, smoothing | `stage`, `smooth` | exist |

Undo cannot swap a minute of audio in one block. Each frame has a stamp: which overdub last wrote
it, and whether it is showing what that overdub replaced. A bit for each overdub says whether it is
undone. A frame is put right when it is next played, and the picture looks through the stamps.

### Tests and specifications

`plugins/jigloop/src/tests.rs` and `tests/jigloop.test.js`: bit-transparent when empty and while
recording; a loop repeats bit for bit but for its last 5 ms; a drum on the first frame keeps its
attack; no step at the seam over twice the signal's own; undo takes away the whole of the last
overdub and brings it back, also when pressed again part way round; Keep at 50% halves each pass;
with Sync on Bar the loop is exactly 96000 frames at 120 BPM in blocks of 128 and 37; a synced loop
follows a stop, a start and a jump; 3000 presses in a random order stay bounded; the editor's words
follow the module's state.

### Reference

`~/github/downspout/plugins/loopdelay`, whose Loop mode captures one set length and overdubs
without stopping. Nothing was ported.

### Decisions (2026-12-23)

- A plugin of its own, not a mode of JigDelay: recording and overdubbing need other controls and
  far more memory than a delay.
- One level of undo, and an overdub is one step however long it ran.
- The audio is not saved. Plugin state is at most 8192 bytes, and assets are files the user loads.
- Not built: several loops at once, half speed and reverse, and following a change of tempo.
