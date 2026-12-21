// plugins/jigspect/plugin.js
//
// What JigSpect is; bin/generate.js makes the profile, src/params.rs and the
// processor, and ui/view.js draws the spectrum. The sound passes through
// untouched: every control changes only what is drawn. The readings are two
// traces of 128 log-spaced bands each, the main signal and the sidechain's.

const choices = labels => labels.map((label, value) => ({ label, value }))
const BANDS = 128

export default {
  name: 'jigspect',
  label: 'JigSpect',
  comment: 'Shows the frequency content of a signal as it plays, so you can see what you are hearing: which frequencies are building up, where a resonance is, how two tracks overlap. A second signal on the sidechain can be overlaid for comparison. The sound passes through untouched.',
  sidechain: true,
  ports: [
    { symbol: 'resolution', name: 'Resolution', default: 2, minimum: 0, maximum: 3, displayPriority: 100,
      scalePoints: choices(['2048', '4096', '8192', '16384']),
      comment: 'FFT size: more is finer in frequency and slower in time.' },
    { symbol: 'averaging', name: 'Averaging', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 99,
      comment: 'Smoothing over time.' },
    { symbol: 'slope', name: 'Slope', default: 4.5, minimum: 0, maximum: 6, unit: 'db', displayPriority: 98,
      comment: 'Tilts the display about 1 kHz, in dB per octave, so a balanced mix reads roughly flat. 4.5 is the usual.' },
    { symbol: 'range', name: 'Range', default: 1, minimum: 0, maximum: 2, displayPriority: 97,
      scalePoints: choices(['60 dB', '90 dB', '120 dB']), comment: 'Height of the display.' },
    { symbol: 'peak_hold', name: 'Peak hold', default: 1, minimum: 0, maximum: 1, displayPriority: 96, scalePoints: choices(['Off', 'On']),
      comment: 'Draws a line at the highest each band has reached.' },
    { symbol: 'channel', name: 'Channel', default: 0, minimum: 0, maximum: 4, displayPriority: 95,
      scalePoints: choices(['Sum', 'Left', 'Right', 'Mid', 'Side']), comment: 'Which signal is analysed.' }
  ],
  readings: [
    ...Array.from({ length: BANDS }, (_, i) => `main${i}`),
    ...Array.from({ length: BANDS }, (_, i) => `key${i}`)
  ]
}
