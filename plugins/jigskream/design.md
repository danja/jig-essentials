# JigSkream: Growl and Scream Filter

> **Status: built (2026-12-24).** Everything above "Building notes" is the manual.

## What it is for

Turning a plain bass into a talking dubstep growl. A screaming, saturated filter feeds a mouth
that moves between vowels in time with the music, with a rough throat, a heavy squeeze and a
clean sub underneath. With **Growl** at 0 it is the scream filter alone, for leads, squelches
and drones.

## Quick start

1. Put it on a bass with plenty of harmonics, such as a saw, and play one note at a time.
2. Choose a **Preset** at the top of the editor.
3. Set the vowels at each end of the movement with **Vowel from** and **Vowel to**, and how
   long it takes with **Talk length**.
4. Turn up **Throat** for dirt. Past 50% a rattle an octave down joins in.
5. Set **Sub** by ear with your speakers' low end in mind, then **Output**.

Put a limiter after it before turning things up: high Resonance and Scream ring loudly.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Growl | `growl` | 0 to 100% | 100% | How much of the talking stage there is. At 0 it is not run at all |
| Vowel from | `vowel_from` | 0 to 100 | 0 | OO 0, OH 25, AH 50, EH 75, EE 100, and everything between |
| Vowel to | `vowel_to` | 0 to 100 | 100 | The same scale |
| Talk length | `talk_length` | 1 bar to 1/32 (ten choices) | 1/8 | One movement, at the host's tempo. A bar is four quarter notes |
| Talk shape | `talk_shape` | Sine, Open, Close, Snap, Gate, Random | Sine | How the mouth travels |
| Talk starts | `talk_start` | Each note, Song beat | Each note | Each note starts the movement again; Song beat locks it to the song's position |
| Throat | `throat` | 0 to 100% | 45% | Roughness from the note's own pitch, then the rattle |
| Smash | `smash` | 0 to 100% | 70% | Squeezes the body and the edge to one level |
| Mouth size | `mouth_size` | −12 to +12 semitones | 0 | Moves the vowels and not the note: monster below, gremlin above |
| Sub | `sub` | 0 to 100% | 80% | The input's clean low end, below 110 Hz |
| Input | `input` | −24 to +24 dB | 0 dB | Gain into the scream filter |
| Cutoff | `cutoff` | 20 Hz to 20 kHz, logarithmic | 7.1 kHz | |
| Scream | `scream` | 0 to 100% | 46.5% | How close to Cutoff the feedback is kept |
| Resonance | `resonance` | 0 to 100% | 100% | The peak, and how much is fed back |
| Track | `track` | 0 to 100% | 0% | Input into the feedback, which pulls the ringing towards the note |
| Morph | `morph` | −100 to +100% | 0% | Turns the low-pass into a high-pass as Cutoff rises, or below 0 as it falls |
| Oversampling | `oversampling` | 2x, 4x | 2x | |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | −6 dB | Shared Output stage |

With **Each note**, a note is heard in the sound itself: a rise well above the recent level, at
most once in 80 ms. Notes that run into each other may not be heard. Send the same part to the
plugin's MIDI input and every note counts.

## Inputs, outputs and latency

- Stereo in, stereo out, and MIDI in for note starts. Uses the host's tempo and position.
- Latency is 37 frames at both settings of Oversampling, and reported. The dry path is aligned.
- The throat works by delaying the voice about 1.3 ms, up to 2.4 ms at full Throat. That is part
  of the sound and not reported, so a Mix between 0 and 100% combs a little when Growl is up.

## How it works

```
in → input gain → (+) → saturate → low-pass, morphing → ┬→ talking stage → mix → output → out
                   ↑                                    │
                   └── loss ← saturate ← high-pass ←────┘   fed back 62.5 µs later

talking stage:  clean input below 110 Hz ─────────────────────────────── sub ──┐
                filter above 110 Hz → throat → drive → 5 formants → drive      │
                                    → squeeze in two bands → input's level → (+)
```

## Editor

A **Preset** menu first. Choosing one sets every control but Oversampling, as if by hand, so the
host can undo and save it. The menu says "My own settings" when the controls match none of them.

The picture is one movement of the mouth, left to right, on a scale of vowels. Drag **F** for the
vowel it starts from and **T** for the one it goes to; with a handle focused, Up and Down move it
by 5, and Shift makes the steps finer. A shaded band stands for Random, which holds a new vowel
each time. A sentence underneath says the same in words. A line shows where the mouth is now. It
is hidden when the system asks for reduced motion, and the vowel is always given as text.

The controls are in three tabs: Growl, Scream filter and Output.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Saturation | `shaper::Tanh`, first-order ADAA | built here |
| Filters, formants and crossovers | `filter::Svf` | exists; `flush` added here |
| Oversampling | `Oversampler`, padded to its longest delay | exists |
| Throat delay | `FractionalDelay` | exists |
| The movement and note detector | `src/mouth.rs` | in the plugin |
| The talking stage | `src/voice.rs` | in the plugin |
| Mix, Output | `stage` | exist |

### Measured against Skream

Skream built from its C++ source, with both fed a 50 Hz saw at 48 kHz for each of its 16 presets:

- The level is within 0.05 dB on 15 of them. Robot Vowels, whose Random vowels come from another
  generator, is 0.3 dB lower.
- In octave bands, the balance is within 1 dB from 40 Hz to 2.5 kHz on those 15, and
  within 2 dB to 5 kHz. Above 5 kHz, where there is much less energy, it is up to 7 dB brighter
  than Skream: antialiasing at 48 kHz dulled the original's top.
- For a held EE at 44, 175 and 349 Hz, what is not a harmonic of the note is 7 to 12 dB lower
  than in Skream at 2x, and up to 5 dB lower again at 4x.

### Tests and specifications

- Vowels stand on their formants; the mouth moves the tone more than 10 dB and the filter alone
  less than 0.5 dB.
- In Song beat the mouth is where the beat says. A note after a rest and a MIDI note start the
  movement again; a held note and a note-off do not.
- Every control is heard. Growl fades in and out without a step.
- No howl above 9 kHz with a high Cutoff and Resonance, at either Oversampling.
- The same output in blocks of 1, 37 and 128 frames; finite and bounded with every port at both
  ends; silence stays silent.
- `tests/jigskream.test.js` holds the drawn movement to the built module, plays every preset, and
  works the editor in a stub frame.

### Decisions (2026-12-24)

- **No MIDI controllers.** Skream has ports that map its controls to MIDI CC numbers. A Jig host
  automates ports itself, so they are left out.
- **Names.** Skream's Drive is Input here, and its Cutoff percentage is a frequency.
- **The loop is built on time.** Going round takes 62.5 µs, and passes through a loss that is 6 dB
  at 15 kHz. In Skream both were side effects of its antialiasing at 48 kHz, but they decide where
  it rings and keep it from howling, so they stay the same here at any rate.
- **2x and 4x only.** At the base rate, first-order ADAA is not enough for a drive this hard.

### Credits

A port of `~/github/downspout/plugins/skream` (MIT). The scream filter's layout, and the way Scream
follows Cutoff, are after [Scream by Cure Audio](https://github.com/Cure-Audio/Scream), which is
under the MIT licence. None of its source is copied here, and its notice is kept with thanks:

> Copyright 2025 Cure Audio, exacoustics, Xynth Audio
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
> associated documentation files (the "Software"), to deal in the Software without restriction,
> including without limitation the rights to use, copy, modify, merge, publish, distribute,
> sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or
> substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
> NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
> NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
> DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
> OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
