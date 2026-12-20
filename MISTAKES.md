# Mistakes

Newest first. What happened, root cause, prevention.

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
