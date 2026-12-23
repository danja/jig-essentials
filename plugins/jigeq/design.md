# JigEQ: Eight-band Parametric EQ

> **Status: built (2026-12-21).** Everything above "Building notes" is the manual.

## What it is for

A surgical and musical EQ for tracks and buses. Eight bands cover the audible range; each can
be a bell, a shelf, a cut, a notch or a band pass, and can act on both channels, one side, or
Mid or Side alone. Bells and shelves can follow level, and a linear-phase mode changes the tone
without shifting parallel tracks against each other.

## Quick start

1. The first eight bands are off. Switch one on and choose its type.
2. Drag its handle on the graph, or focus it and use the arrow keys for frequency and gain.
   Page Up and Page Down change Q; Space switches the band on or off.
3. Leave **Phase** at Zero latency for tracking. Choose Linear for mastering, before playing, or
   Linear, fine lows when a low cut or a narrow low band must be exact.
4. Watch the figures under the graph: they say everything the handle position does.

## Controls

The shared **Output** and **Stereo mode** ports and the global **Attack**, **Release** and
**Phase** are followed by eight identical runs of band ports, grouped as Band 1 to Band 8.

| Band control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| On | `b<n>_on` | off / on | off | Whether the band is in the circuit |
| Type | `b<n>_type` | Bell, Low shelf, High shelf, Low cut, High cut, Notch, Band pass | see below | Preset frequency per band: 30, 100, 250, 700, 2k, 5k, 10k, 18k Hz |
| Frequency | `b<n>_freq` | 20 Hz to 20 kHz, logarithmic | per band | Centre or corner frequency |
| Gain | `b<n>_gain` | −24 to +24 dB | 0 | For bells and shelves only |
| Q | `b<n>_q` | 0.1 to 30, logarithmic | 0.71 | Higher is narrower. Above 0.71 on a cut adds a corner peak |
| Cut slope | `b<n>_slope` | 6 to 48 dB/oct | 12 dB/oct (ends 12) | For the low and high cuts only |
| Channel | `b<n>_channel` | Both, Left or Mid, Right or Side | Both | Which channel or sum the band acts on |
| Dynamic range | `b<n>_dynamic` | −24 to +24 dB | 0 | How far gain moves with level. Negative turns down, positive up, 0 is off. Bells and shelves only |
| Dynamic threshold | `b<n>_threshold` | −70 to 0 dB | −30 dB | Level in the band above which gain moves, 1 dB per 2 dB over |

**Phase** is Zero latency, Linear or Linear, fine lows. **Attack** (0.5–200 ms) and **Release** (10–2000 ms)
govern the dynamic bands. An external key on inputs 3 and 4 replaces the input as the dynamic
detector's source; without one, the band listens to itself.

## Inputs, outputs and latency

- Stereo in, stereo out, with an optional stereo key.
- Zero-latency mode reports 0 frames. At all defaults the output is the input, bit for bit.
- Linear phase reports 2176 frames (45 ms at 48 kHz): 2048 for the half of its 4096-tap kernel
  and 128 for the convolver's block. The host is told when the mode changes.
- Linear, fine lows reports 8320 frames (173 ms at 48 kHz), for a kernel four times as long.
- In Linear, steep low cuts below about 40 Hz are gentler than the curve drawn. Linear, fine lows
  plays them as drawn. Set the mode before playing rather than during a take.

## How it works

```
in L/R → [8 bands: matched digital sections, or linear-phase kernel] → output → out L/R
                    ↑ dynamic gain from the band's own key range
```

Each band is built from up to four second-order sections after M. Vicanek's matched design:
the poles follow the analogue prototype mapped by z = exp(sT), and the zeros are fitted at DC,
the centre and Nyquist. This holds the shape to the top of the range instead of cramping it.
Settings glide over about 20 ms and sections are redesigned every 32 samples while moving, so
a sweep does not click. In linear phase the magnitude of those same digital sections becomes a
symmetric kernel of 4096 or 16384 taps, built a slice per block and convolved, giving the same
tone with a pure delay.

A dynamic band cannot wait for a new kernel, which takes many blocks to make. In linear phase each
has a second kernel, holding only the difference its whole range makes, and the amount mixed in
follows its detector. All the parts share one delay, so the phase stays linear while the band
moves. The key is delayed by the same amount, so a band moves with its sound and not ahead of it.
At full range and at rest the curve is exact; part way there it is a blend of the two, which
differs a little from the zero-latency shape on the skirts of the band.

The dynamic detector hears only its band's slice of the key, so a low band is not opened by a
loud high one.

## Editor

The response over a live 80-bin spectrum, with a numbered handle on each band.

- Drag a handle for frequency and gain, or focus it: arrows for frequency and gain, Page Up and
  Page Down for Q, Space to switch the band on or off, Shift for fine steps.
- The type select and on/off button under the graph act on the focused band.
- A detail line names the chosen band's type, state, frequency, gain, Q and live movement. Each
  handle announces the same about itself to a screen reader.

`ui/curves.js` holds the band curve; a Node test holds it against the built module over seven
settings and seven frequencies.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Matched analogue sections | `jig_dsp::eq` | exists; holds to 20 kHz |
| Linear-phase kernel and convolver | `jig_dsp::LinearPhase` | exists, shared with JigTilt |
| Spectrum for the editor | `jig_dsp::spectrum` | exists |
| Output and stereo modes | `jig_dsp::stage` | exist |
| Curve drawing | `ui/curves.js` | exists, inlined into the editor |

### Tests and specifications

`plugins/jigeq/src/lib.rs` and `tests/jigeq.test.js`: all defaults bit-transparent; each band
does what its type says in both phase modes; a side band leaves the middle alone; a dynamic band
moves only when its range is loud; linear phase is a symmetric kernel at the reported latency;
a 30 Hz low cut in Linear, fine lows is within 1.2 dB of the zero-latency one from 20 Hz at 12 and
24 dB/oct; dynamic bells and shelves move as far in both linear modes as with no latency (0.7 dB),
overlapping ones within 1 dB, and only once their sound arrives;
the curve the editor draws is within 1 dB of the module played through the real processor; and
switching phase reports the change in latency and back.

### Decisions (2026-12-23)

- Two linear modes, not one longer kernel: 173 ms is too much to pay for a mix that has no steep
  low cut. The new choice is last, so saved projects keep their meaning.
- The moving kernels are always the short ones, delayed to line up with the long one. A dynamic
  band narrower than the short kernel can show, below about 40 Hz, is a little wider than drawn.
- Moving parts add where bands should multiply. Where two overlap, each amount is set so that the
  sum is right at every band's own centre.
- A range under 0.1 dB is treated as none in linear phase.
- The processing cost with all eight bands dynamic is about 0.14 ms of the 2.7 ms a block has, on
  the machine it was written on.
