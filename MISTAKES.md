# Mistakes

Newest first. What happened, root cause, prevention.

## 2026-12-25: A removed plugin kept its WebAssembly memory

On `dispose` the processor went quiet and kept its module. Chrome gives a page about 125 memories of any size, so the 125th
plugin loaded in a session failed, however many had been removed. A view of the memory in any one field is
enough to hold it. The template now drops the exports, the views and the user's files, and `tests/release.test.js` looks for
anything left in every plugin. Prevention: a view added to the template goes in `release ()` too, which that test checks.

## 2026-12-24: JigSkream howled at 10 kHz where Skream does not

The first port matched Skream on most presets and rang as loud as full scale, or louder, on the ones
with a high Cutoff. Skream saturates with second-order ADAA at 48 kHz, which delays its feedback loop by
two samples and averages it over several. The delay had been carried over and the averaging had not:
it is a loss of 6 dB at 15 kHz inside the loop, and without it the loop feeds back. Calculating the
loop's gain on paper did not settle it, since the filters saturate; comparing with the original did.
The loss is now part of the loop, in seconds rather than samples, and a Rust test looks for a howl.
Prevention: when a port replaces an antialiasing method, list what the old one did besides, and compare
with the original's output over all of its presets before writing anything else.

## 2026-12-23: Most editors showed a scrollbar in Jiggy with nothing to scroll

`ui/common.js` measured its height beside whatever scrollbar the frame had at the time. A graph is
taller when it is wider, so that height was the one at which the narrower page just fitted: the host
granted it and the scrollbar never went, taking 15 px of width from 18 of 26 editors. The stand-in
page the editors had been looked at on never opens a frame too short, so it did not show. A first fix
measured without the scrollbar alone, and JigTilt then kept one, since its text wraps beside it and is
taller. The editor now asks for the taller of the two heights, a test in `tests/common-ui.test.js`
covers both, and the editors have been opened in Jiggy's own frames. Prevention: look at an editor in the real host,
since the host sets the frame's size.

## 2026-12-23: Every plugin glided from its defaults into the first note of a render

A host sets every port before the first block. The module was made at the defaults, so its smoothers
took those as where they were and glided to the settings over 20 ms, under the first note: at Output
-24 dB it came out up to 24 dB too loud. The tests set a port and then let it settle before measuring,
which hid it. Settings that arrive before the first block are now taken at once
(`smooth::set_starting`), and `tests/start.test.js` holds every plugin with an Output or a Mix to it.
JigDistort's auto-gain had a fault of the same kind of its own: it started at unity, so the first note,
and the first after a long rest, came out at the full gain of Drive. When a test waits for something to
settle, write another for what is heard before it has.

## 2026-12-23: JigLoop's tests passed in release and overflowed the stack in `npm test`

The shared `stability` helper reset a plugin with `*i = *instance()`. A release build elides the
copy and a debug build puts it on the stack, where JigLoop's 50 MB does not fit. The helper now
zeroes in place. `npm test` runs the debug build, so run `cargo test -p <name>` without `--release`
before calling a plugin's tests done.

## 2026-12-23: JigLoop's first seam softened the first drum of every loop

The seam blended the input that followed the end of the recording into the loop's start. When the
player stopped on the button that input was silence, so the first 5 ms faded in and a drum on the
beat lost its attack on every pass. The Rust tests missed it because they skipped the first 240
frames. Blend the audio from before the start into the end instead, and when a test skips samples,
write another that says what is allowed to happen in them.

## 2026-12-23: JigSynth's editor was blank because a component was destructured

`const { controls } = jig.components` built cleanly and threw "controls is not a function" when the
page ran. The generator decides which component files to inline by looking for the text
`jig.components.<name>`, so it left the file out without a word. Write the name in full
(`const controls = jig.components.controls`), and give every editor a Node test that opens it.

## 2026-12-23: A new choice on a port was silently clamped to the old range in Rust tests

JigEQ's third Phase setting behaved exactly like the second. `src/params.rs` still held the old
maximum, because `cargo test` does not run the generator, and `set_param` clamps to it. After
changing `plugin.js`, run `bash bin/build-plugin.sh <name>` before `cargo test -p <name>`.

## 2026-12-23: JigDrum went over the data limit on `exp2`, as JigTilt had

The full gate caught it; the plugin's own suite did not. It is the libm table problem logged on
2026-12-20 and listed in `docs/building-plugins.md`. Run `node --test tests/modules.test.js` after
every module build, not only at the end.

## 2026-12-23: The published site's tables could not be read on a phone

`overflow-wrap:anywhere` on the page let five-column tables shrink until words broke a letter or
two at a time, so the scrolling meant for them never started. No one had looked at the site at
phone width. Rows now stack below 36rem. In the first version of that, a cell holding text and
code split into separate grid items under the wrong label, which only a picture showed. After
changing `bin/essentials.css` or the page templates, look at the catalogue, a manual and a guide
at 320 and 390 px. New file types also need a line in `deploy/jig-essentials.conf`, since nginx
sends `nosniff`; `tests/site.test.js` checks that.

## 2026-12-22: Editor layout faults that the stub-frame tests could not see

The first look at this week's editors in a real browser found JigBeatGen's grid running off the
right edge at 320 px, with half of each lane out of view, and JigVerb's top time label clipped.
The Node tests run a page in a stub with no layout, so they pass either way. After changing an
editor, look at it in a headless browser at 640 and 320 px wide, with an `init` and some
readings posted from a stub host page on localhost.

## 2026-12-22: JigVerb's first Shimmer ran away at 16 kHz

With the longest Decay and the smallest Room, noise into Shimmer grew without end. Two guesses
(too much loop gain, then piled-up lows) each helped a little and did not fix it; listing the
level per band found it at once. Reading a delay line at double speed folds a frequency f above
a quarter of the sample rate to rate − 2f, and a third of the rate maps to itself, so the loop
fed one tone. Low-pass before a shift up, not after, look at the spectrum before adjusting a
loop's gain, and test any feedback effect with sustained noise at its longest setting. A second
check, that the tail dies when the input stops, belongs beside the check that it is bounded.

## 2026-12-22: JigBeatGen's larger state overran a test's 8-byte buffer

Saving the grid's 128 cells after the reroll count panicked in an existing test that passed
`save_state` an 8-byte buffer; the host's is `STATE_BYTES`. `save_state` now writes the
reroll count alone when the buffer is too small, and the new test uses `STATE_BYTES`. When
state grows, check every caller's buffer, and keep the old, shorter form loadable. In the
same change, an editor test's stub readings marked a cell both played and forbidden, which
the module never reports: build stub readings the module could send.

## 2026-12-22: JigChordGen and JigBassGen tests assumed settings they did not set

The first draft of JigChordGen's Incoming roots timing test set Voice leading 0% on the
plugin under test but left the reference run at its default 70%, so the written chords were
voiced differently and bar 2 failed. JigBassGen's walking test expected B below C from a
held chord, but the plugin's default Scale is Minor, where the step below C is B♭. Set
every port an expected note depends on, build a reference with the same settings as the run it is
compared with, apart from the one thing being tested, and check that the tested bars are
not already what the feature would produce (here, bar 1 is G as written and A minor rooted).

## 2026-12-22: JigFilter's 24 dB/oct band-pass lost level as Resonance rose

Both SVF sections' band outputs were divided by the resonant section's Q, but the second is
a Butterworth whose band peaks at 1/sqrt(2). At 80% resonance the band-pass was about 25 dB
down at its own centre, against the manual's "unity at the cutoff". The Rust test checked
only the 12 dB/oct band's shape, so it passed. Found when the new editor described the
curve. Divide each section by its own Q, and test a documented level at every slope and at
more than one resonance.

## 2026-12-22: JigFilter and JigMod editor test expectations worked out by hand

Three first-draft assertions were wrong, not the code (the third, in JigMod, put −0.5 at
y = 120 when the swing is 70 about a centre of 80): the ladder's gain at the cutoff at 20%
resonance (−9.9 dB, not −6.9) and 1 kHz's place on the log axis (log10(50) / 3 of the way,
not half). Compute an expected value from the formula in the test, or check it with a
one-line script, before writing it down as a literal.

## 2026-12-22: stepGrid test declared its ports in a second init

The `stepGrid` test sent a second `init` to declare `rest_1`..`rest_4`, but `ui/common.js`
hears only the first, so `jig.set` found no port and sent nothing. It also expected the
summary to change on click, while views redraw only on the host's echoed `parameter`
(messaging.md 2.3). `frame()` now takes the profile's ports for its one `init`, and the test
echoes each request back as a host would. Give a stub frame everything in its first `init`,
and echo every `jig.set` the test means to see take effect.

## 2026-12-22: JigDistort view looked a port up by symbol on `jig.ports`

The first draft of the view read `jig.ports.mode`, which is undefined: `jig.ports` is the
`PORTS` array, and `init` refills it in place. Found by reading `ui/common.js` before the
first test run. Use `jig.ports.find(p => p.symbol === 'mode')`, or `jig.params` for a value.

## 2026-12-22: JigLimit auto-release test measured the delayed loud signal

The first recovery test checked the output immediately after the loud burst ended and saw the
ceiling: the lookahead and clipper delay meant loud audio was still arriving for `latency()`
frames. Wait `latency()` frames of quiet before measuring the gain recovery. The history test
likewise expected linear gains while `read()` stores dB reductions, and its `Option<impl Fn>`
was moved into a reused `Fn` closure; use `signal.as_ref()` and assert negative dB.

## 2026-12-22: component inlining made every other generated editor stale

Adding `componentsFor` to `bin/generate.js` emitted an extra blank line in editors with no
components, so `tests/generated.test.js` failed on every plugin but the four refactored ones.
Root cause was a template that appended a newline whenever `components.sources.length` was
non-zero but emitted bare `${view}` otherwise, changing the surrounding join. Make the
generated string identical for the empty case (`components.sources.length ? ... + '\n' : ''`)
and run `npm run build` after changing the generator, not just the four affected plugins.

## 2026-12-22: JigGlue history test assumed intervals reset on the input change

The first Rust history test ran three long blocks and called `read()` once per block, expecting
28 snapshots, and then asserted recovery immediately after the loud passage. `read()` is the
snapshot boundary: it must be called every 4800 frames. It also seeds the next interval's
`deepest` with the current gain, so the first quiet snapshot repeats the loud depth and
recovery appears two snapshots later. Call `read()` at each snapshot boundary and assert the
gain carried into the first quiet interval; make the Node test read the reduction at index 0
rather than the first history bin.

## 2026-12-21: patches used unchecked source context

Two draft patches failed to match the JigComp header. Use the exact source
line, including comment prefixes and line breaks, as patch context.

## 2026-12-21: latency tests assumed Mix had settled

The JigComp DSP and worklet tests expected a dry signal while Mix was still
ramping from its default. Let Mix settle before measuring the blend, and set
the compressor to unity when measuring only the worklet's delay.

## 2026-12-21: ambiguous accumulator in a new test helper

`null_error` would not compile: `let mut worst = 0.0` had no type before the first
`max` call. Root cause was relying on inference from a method argument instead of
typing the accumulator. Give literal accumulators an explicit `f32` (or `f64`)
when their first use is a generic method, and compile the crate before moving on.

## 2026-12-21: changes missed between worklet calls

Loop wraps inside a render segment were missed, fractional MIDI edges could be sent
early, and delayed engine swaps could leave the host compensating the wrong latency.
The processor only split at input events and only checked latency after parameter
changes. Split at loop boundaries, assign events after rounding to samples and check
the active delay after processing. Exercise the generated processor with fractional
positions and a single mode change followed by steady controls.

## 2026-12-21: the sound could disagree with the saved project

The processor ignored failed restores, and replacing an in-place SoundFont could
overwrite a bank while its old bytes remained in the save cache. Check the return
values, report the fallback, restore the cached bank on rejection and test a reopen.
Validate the whole noise profile before changing any bin. Also test readings during
bypass, since JigPMix skipped updating its unit at full probability.

## 2026-12-21: overstating implementation coverage

I described all 40 plugins as implemented before comparing them with the backlog.
I relied on the Built rows and passing checks, which also cover intentionally reduced
versions such as the single-sample JigSampler. Check each plan against the source and
exercise the processor boundary before reporting feature coverage. Compare the final
review table with the plugin folders, which caught a missing JigDenoise row this time.

## 2026-12-20: the libm tables bit again, and an auto-gain measured the wrong moment

**What happened.** JigFilter's first build failed the data guard (4922 bytes) because I called
`exp2`, `expf` and `log10f`, the very functions this file already says link tables. Separately,
JigDistort's auto-gain made the first 37 frames of output three times too loud and failed the
validator's peak bound.

**Root cause.** I did not look at the entry below before writing. The auto-gain compared the
shaped signal, which comes out 37 frames late, with the clean input as it was now, so for 37
frames it saw a signal with no output and turned the gain up to its limit.

**Prevention.** Use `exp`, `log`, `log10` and `pow` (f64) in plugins, never the f32 or base-2 forms.
A level measured on two paths is measured at the same point in the signal: delay one to match.

## 2026-12-20: a test run filtered down to failures hid a compile error

**What happened.** While writing JigGlue's tests I filtered `cargo test` output to lines with
`panicked` or `test result`. A type error stopped the build, no test ran, and the filter printed
nothing, which I read as "all passed".

**Root cause.** The filter could only show tests that ran. Silence was not a result.

**Prevention.** Always keep a `test result` line in the filter and treat its absence as a
failure; or print `error` lines too.

## 2026-12-20: JigTilt's design said 4096 frames of linear-phase latency; it is 4224

**What happened.** The design doc, written before the code, gave the latency of an 8192-tap
linear-phase kernel as 4096 frames (85 ms). The built figure is 4224. The plugin's caution and
the editor's text were nearly written from the doc's number.

**Root cause.** I counted the kernel's half-length and forgot the convolver's own block of 128
frames, which `LinearPhase::LATENCY` includes. I did not read the constant before writing the
number down.

**Prevention.** State a latency in a doc or a caution only from the constant in the code
(`Linear::LATENCY`). Node tests now hold the editor's figure and the reported latency to 4224.

## 2026-12-20: libm's exp2, log2, logf and expf quadrupled a module's data

**What happened.** JigTilt's first build failed `tests/modules.test.js` with 4850 bytes of
initialised data against a limit of 4096. The other plugins have 390 to 1786.

**Root cause.** The guard exists to catch a buffer baked into the module, so I first looked
for one. There was none: `libm` links a lookup table for each of `exp2`, `log2`, `logf` and
`expf`, and JigTilt was the first to call them. Swapping them for `exp` and `log`, which the
other plugins already use, brought the data to 754 bytes and the module down by 4 KB.

**Prevention.** Prefer the maths functions already linked, and check the data size after
adding one (the test names the number). Added to the list in `docs/building-plugins.md`.

## 2026-12-19: a sparse frequency grid hid large EQ errors

**What happened.** `eq::tests::responses_follow_the_analogue_ones_to_20_khz` failed by
1 dB on one bell. A sixth-octave sweep showed the real errors were far larger: a 10 kHz
cut bell was 6.6 dB off near 8.5 kHz, and a 2nd-order low cut's stopband flattened to
18 dB above its analogue at -42 dB.

**Root cause.** The matched design maps poles exactly but fits the numerator at only DC,
the centre and Nyquist. That is poor where the zeros are the resonant part (cut bells,
low-shelf cut, high-shelf boost) and wrong where both zeros belong at DC (high pass). The
test checked nine fixed frequencies, which fell between the worst points.

**Prevention.** Test a filter's response on a dense sweep, never a handful of points. The
designs now invert the reciprocal section when the zeros are nearer the jw axis, and give
the high pass Vicanek's dedicated form with a double zero at DC.

## 2026-12-14: overwrote .gitignore

**What happened.** While scaffolding the Cargo workspace, `.gitignore` was written with
`cat >`, replacing the existing 149-line file with two lines (`target/`, `node_modules/`).

**Root cause.** The directory was listed with `ls -R`, which does not show dotfiles, so the
existing `.gitignore` was not seen before writing.

**Prevention.** List with `ls -a` before creating a file. Append to configuration files
(`>>`, or an edit) rather than writing them whole, unless the file is known not to exist.
