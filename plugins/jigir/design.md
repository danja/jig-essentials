# JigIR: Convolution

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Plays a sound through a recorded space or device: a real hall, a guitar cabinet, a vintage
plate, or any sound used creatively as an impulse response. Load a WAV file of the impulse
response, then shape it.

## Quick start

1. Choose a built-in **Response**, or load an impulse response (a `.wav` file) with the
   host's file chooser.
2. On a send set **Mix** to 100%, or on an insert set it to taste.
3. Shorten the tail with **Decay**, or make the space bigger or smaller with **Stretch**.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Response | `response` | Small room, Medium room, Hall, Plate, Loaded file | Hall | The built-in responses need no file. Loading a file selects it |
| Pre-delay | `predelay` | 0 to 250 ms | 0 ms | |
| Decay | `decay` | 10 to 100% | 100% | Fades the response's tail earlier |
| Stretch | `stretch` | 50 to 200% | 100% | Resamples the response: longer and lower, or shorter and higher |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

Changing Decay or Stretch rebuilds the kernel off the audio path and crossfades to it.

## Inputs, outputs and latency

- Stereo in, stereo out.
- The file can be a mono, stereo or true-stereo (4-channel) impulse response, up to 10 s at
  48 kHz. It is a `jig:asset` the user replaces, and is saved with the project.
- No added latency: the first partition is processed directly.

## How it works

```
in L/R → pre-delay → non-uniform partitioned convolution (direct head, FFT tail)
       → mix → output → out L/R
```

The kernel is normalised on loading, so that different files play at similar loudness.

## Editor

The response's waveform and its decay envelope, with the file's name, length and channels as
text.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Uniform partitioned convolution, crossfaded kernels | `convolve` | exists |
| Non-uniform partitioning (zero-latency head) | `convolve` | to write |
| Real FFT | `fft` | to write |
| WAV parsing (PCM 16/24/32, float) and resampling to the host rate | new `wav` module | to write. JigSampler and JigGM reuse it |
| Asset loading | `Plugin::asset_buffer`, `asset_loaded` | exists |
| Mix, Output | `stage` | exist |

The buffer for the largest file is preallocated. Kernel rebuilding happens outside
`process()`, in a step the plugin runs between blocks over several calls, without allocating.

### Tests and specifications

- An impulse response of one unit sample is bit-transparent at Mix 100%.
- The output equals a direct convolution in f64 within −100 dB, for a 2 s random response.
- No added latency: the output's first sample responds to the input's first sample.
- True stereo: the L→R and R→L paths are applied, verified with a 4-channel test response.
- A file that cannot be used is refused with `asset_loaded` returning false, and the previous
  response keeps playing.

### Reference

- Gardner (1995), "Efficient convolution without input-output delay", for the zero-latency
  partitioning. `~/github/downspout/plugins/nam` has one implementation.
- The IR stage of `ferrite` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Four built-in responses, synthesised in code at init (exponentially decaying, filtered, decorrelated noise for each channel): Small room, Medium room, Hall and Plate. The plugin then makes sound with no file, `check-plugin` can render it, and nothing needs a licence. A `response` port chooses between them and the loaded file.
