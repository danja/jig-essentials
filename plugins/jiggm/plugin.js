// plugins/jiggm/plugin.js
//
// What JigGM is; bin/generate.js makes the profile, src/params.rs and the processor from it. The
// bank is a jig:asset the user replaces. `default.sf2` is a valid bank with no presets, so the
// built-in synthesised sounds play until a real one is loaded, and play for any program a loaded
// bank does not have.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jiggm',
  label: 'JigGM',
  kind: 'instrument',
  comment: 'Plays every General MIDI sound: 128 programs on sixteen channels, with the drum kit on channel 10. It starts with a small set of synthesised sounds; load an SF2 SoundFont with the host\'s file chooser for realistic ones.',
  cautions: ['A SoundFont can be up to 24 MB; a bigger one is refused. SF3 (compressed) banks are refused, and 24-bit banks play at 16 bits. The bank is read where it was loaded, so a file that is refused leaves the built-in sounds playing, not the bank before it.'],
  tailFrames: 480000,
  asset: { key: 'bank', file: 'default.sf2', mediaType: 'application/octet-stream', maxBytes: 24000000 },
  ports: [
    { symbol: 'polyphony', name: 'Polyphony', default: 1, minimum: 0, maximum: 3, displayPriority: 100, scalePoints: choices(['16', '32', '64', '128']),
      comment: 'The most voices sounding at once. The oldest is let go first. A note can use more than one voice.' },
    { symbol: 'reverb', name: 'Reverb', default: 30, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 90,
      comment: 'Scales each channel\'s reverb send (controller 91).' },
    { symbol: 'chorus', name: 'Chorus', default: 30, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'Scales each channel\'s chorus send (controller 93).' },
    { symbol: 'tuning', name: 'Tuning', default: 440, minimum: 415, maximum: 466, unit: 'hz', displayPriority: 70, comment: 'The pitch of A4.' },
    output({ displayPriority: 30 })
  ],
  readings: [
    'voices', 'presets', 'bank',
    ...Array.from({ length: 16 }, (_, i) => `program${i}`)
  ]
}
