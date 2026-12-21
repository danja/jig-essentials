# JigIR: Convolution

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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
| Response | `response` | Small room, Medium room, Hall, Plate, Loaded file | Hall | The built-in responses need no file. Loading a file after the first selects it |
| Pre-delay | `predelay` | 0 to 250 ms | 0 ms | |
| Decay | `decay` | 10 to 100% | 100% | Fades the response's tail earlier |
| Stretch | `stretch` | 50 to 200% | 100% | Resamples the response: longer and lower, or shorter and higher |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

Changing Decay or Stretch rebuilds the kernel off the audio path and crossfades to it.

## Inputs, outputs and latency

- Stereo in, stereo out.
- The file can be a mono, stereo or true-stereo (4-channel) WAV impulse response (PCM 16, 24 or 32 bit, or float), up to 4 s at the host's rate: 196,608 samples. A longer file, a silent one and one with three channels are refused. It is a `jig:asset` the user replaces, and is saved with the project. A true-stereo file's channels are, in order, L to L, L to R, R to L and R to R. The plugin ships a short synthetic plate, `default.wav`, as the asset's default.
- No added latency: the first 256 samples of the response are convolved directly.

## How it works

```
in L/R → pre-delay → non-uniform partitioned convolution (direct head, FFT tail)
       → mix → output → out L/R
```

The kernel is normalised on loading, so that different files play at similar loudness.

## Editor

The response's loudness over time (128 bars, the loudest sample in each slice, in dB), with its
source, channels, length and loudest level as text. The file's name is not known to the module; the
host shows it by its file chooser.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Uniform partitioned convolution, crossfaded kernels | `convolve` | exists |
| Zero-latency head | in the plugin | the first 256 samples direct, the rest uniformly partitioned from sample 256 on, whose block of lag it cancels |
| FFT | `fft` | complex exists; real not needed |
| WAV parsing (PCM 16/24/32, float) and resampling to the host rate | `wav::Wav` | exists. JigSampler and JigGM reuse it |
| Asset loading | `Plugin::asset_buffer`, `asset_loaded` | exists; used here |
| Mix, Output | `stage` | exist |

The buffer for the largest file is preallocated. Kernel rebuilding happens outside
`process()`, in a step the plugin runs between blocks over several calls, without allocating.

### Tests and specifications

- An impulse response of one unit sample is bit-transparent at Mix 100%.
- Mix 0 is the dry signal, bit for bit.
- The output equals a direct convolution in f64 within −100 dB, for a 0.125 s random response (a response of 23 partitions; a direct f64 sum over a longer one is too slow for a test).
- No added latency: the output's first sample responds to the input's first sample.
- True stereo: the L→R and R→L paths are applied, verified with a 4-channel test response of four impulses at different delays. A stereo file keeps its sides apart; a mono one feeds both and has no cross path.
- A file that cannot be used is refused with `asset_loaded` returning false, and the previous
  response keeps playing (the same response to within the FFT's rounding).
- Each built-in response is normalised to unit energy at its louder side, and a small room has gone half a second in where a hall has not. Decay shortens the tail; Stretch 50, 100 and 200% end in that order; Pre-delay 100 ms moves a unit impulse to sample 4800 exactly.

### Reference

- Gardner (1995), "Efficient convolution without input-output delay", for the zero-latency
  partitioning. `~/github/downspout/plugins/nam` has one implementation.
- The IR stage of `ferrite` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Four built-in responses, synthesised in code at init (exponentially decaying, filtered, decorrelated noise for each channel): Small room, Medium room, Hall and Plate. The plugin then makes sound with no file, `check-plugin` can render it, and nothing needs a licence. A `response` port chooses between them and the loaded file.
- The first cut is 4 seconds, not the 10 the plan said. The partitions' spectra for four paths, two
  kernels each, cost 19 MB of module memory at this size; 10 seconds would be 48 MB. A later,
  non-uniform scheme that shares the input transforms and uses larger blocks for the tail could
  reach 10 seconds in less.
- The first file loaded is the plugin's own default asset, and is not selected for the user: the
  response chosen at the time stays. Any later file is, until the Response is changed. A
  restored project reaches the same state through the saved Response.
- The kernel is made from the file or the built-in at the host's rate, resampled with cubic
  interpolation when the file's rate is different. Normalisation (unit energy at the louder
  side) is done once, on loading, and Stretch keeps the loudness by a factor of the square root.
- Decay: from half way to the end of the faded length the response is multiplied by a cosine squared,
  and nothing is kept after it.
- A rebuild makes 16 partitions each block, about 0.1 ms, and crossfades the old and new
  kernels in one block (256 samples). Choosing a built-in response also synthesises it in that
  block (a few milliseconds: the one place the audio thread does more than a few FFTs).
