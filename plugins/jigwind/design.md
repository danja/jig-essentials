# JigWind: Physical Modelling Wind

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Wind instruments played by breath. There are reed (clarinet, saxophone), lip-reed (trumpet,
trombone) and flute models. Breath and expression come from a breath controller, MPE, the
mod wheel or velocity, so phrases swell and fade like a real player's.

## Quick start

1. Choose a **Model**.
2. Play notes. Velocity sets the starting breath. For continuous control, use a breath
   controller (CC 2), the mod wheel, or MPE pressure.
3. Raise **Noise** for a breathier tone, and **Vibrato** for movement.
4. Push **Pressure** high to make the instrument overblow into its upper register.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Model | `model` | Clarinet, Saxophone, Trumpet, Flute | Clarinet | Reed, conical reed, lip-reed or jet |
| Breath source | `breath_source` | Velocity, Breath (CC 2), Mod wheel, Pressure | Velocity | What controls breath during a note |
| Pressure | `pressure` | 0 to 100% | 60% | Scales the breath. High values overblow |
| Embouchure | `embouchure` | 80 to 120% | 100% | Lip or reed tension against the bore |
| Tone | `tone` | 0 to 100% | 50% | Opens the bell for a brighter sound |
| Noise | `noise` | 0 to 100% | 10% | Breath noise |
| Vibrato | `vibrato` | 0 to 100% | 0% | |
| Vibrato rate | `vibrato_rate` | 3 to 8 Hz | 5 Hz | |
| Voices | `voices` | 1 to 8 | 1 | One is monophonic, with legato |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- MIDI in, stereo out. No latency.

## How it works

```
breath (velocity, CC, pressure) → excitation (reed table, lip oscillator or jet)
                                ↔ bore (waveguide, tuned to the note, with loss filter) → bell filter
                                → output → out L/R
```

## Editor

None at first: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Waveguide with fractional delay and loss filter | `waveguide::{Line, Loss}` | exists (shared with JigString) |
| Reed, lip and jet nonlinearities | in the plugin | the reed table and the jet table are STK's; the lip is a driven oscillator (see Decisions) |
| Voice allocator, MIDI and MPE state | `voice::{Voices, Midi}` | exists. Breath comes from the channel's breath controller (CC 2), mod wheel or pressure |
| Seeded noise, vibrato | `osc::Noise`, a sine in the plugin | exists |
| Output | `stage` | exists |

### Tests and specifications

- Each model sounds a pitch within 10 cents of the played note across its range at default
  settings: five notes for each (clarinet 55 to 84, saxophone 50 to 80, trumpet 58 to 82, flute 62 to 91). The tuning compensates the loss filter's phase delay, and a trim loop corrects what the nonlinearity pulls. Measured: the clarinet, saxophone and flute are within 0.5 cent; the trumpet is exact by construction.
- Breath 0 is silent (with Breath source on a controller, a note sounds nothing until it is raised), and breath rising from 0 starts the note without a click (the largest sample step stays under 0.2, and the first 50 ms under 0.02).
- Stable at every setting: bounded output and no NaN for 60 s of a held note on each model at maximum pressure, embouchure, noise and vibrato; the extremes of every port, the lowest and highest notes, and eight low notes at once stay finite and under 1.
- Deterministic for the same MIDI; the Tone brightens, the noise changes the sound; vibrato moves the pitch by over 15 cents peak to peak at 100%; a second note on one voice changes pitch with no new voice and no break in sound; a note-off ends the note within 250 ms and frees the voice.

### Reference

`~/github/downspout/plugins/bore`, a lip-reed waveguide with register capture.

### Decisions (2026-12-20)

- **The saxophone is a clarinet's loop with a stiffer reed table** (offset 0.6, slope −0.4 against 0.7 and −0.3). A real saxophone is conical and sounds all harmonics; this bore is cylindrical and sounds the odd ones. It is the least faithful model here. A conical bore needs two coupled lines (STK's Saxofony) and is not yet written.
- **The trumpet's lip is driven**, not a resonator driven by the bore's pressure (as in STK's Brass). That version was built first and was unstable in register: it would play a fifth away from the note, and a different one on the next note. The driven lip opens and shuts at exactly the note's frequency, with a bore one period long reinforcing its harmonics and the breath holding the lip open longer. The pitch is exact and the register never jumps; the cost is that the bore cannot pull the pitch, so there is no lipping into tune and no overblowing to another partial.
- Each loop is tuned from the phase delay of its own loss filter, and then **trimmed**: a detector (four poles, low-pass at the note's frequency) times up-crossings and moves the delay in proportion to the error, within ±30%. It is not applied to the trumpet. It matters most for the flute, whose jet shifts the pitch by up to 1.4%.
- The flute follows STK's: a jet delay of 0.32 of the loop, the jet table x (x² − 1), end reflection 0.5 and jet reflection 0.5, a loop of 1.5 periods. The jet's push is scaled by the breath, so that without breath the loop gain is 0.5 and the note dies (without it the loop gain was 1 and it rang for ever). Pressure is scaled by 1.6 for the flute: it needs a stronger breath.
- Breath rises with a time constant of 25 ms and falls with 50 ms. Velocity sets a breath from 0.4 to 1 and holds it for the note; the other sources are read live from the voice's channel and are zero while the key is up.
- Voices 1 is monophonic and legato: a note-on while a voice is sounding and held changes its pitch without clearing the loop. Above 1, voices are independent and a new note takes the oldest.
- Vibrato is a sine at the set rate, up to 0.4 of a semitone each way, applied by retuning every 32 frames.
- The output is soft-limited as in JigSynth. A voice is panned by its note, within ±0.3.
