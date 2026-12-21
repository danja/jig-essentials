// plugins/jigtuner/plugin.js
//
// What JigTuner is; bin/generate.js makes the profile, src/params.rs and the
// processor, and ui/view.js draws the display. The sound passes through
// untouched unless Mute is on. design.md says what each port is for.
const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigtuner',
  label: 'JigTuner',
  comment: 'A chromatic tuner for any instrument: it shows the nearest note and how many cents sharp or flat you are. A strobe view shows the finest movements, and a mute option silences the output so you can tune on stage.',
  cautions: ['It listens for one note at a time: play a single string or note.'],
  ports: [
    { symbol: 'reference', name: 'Reference', default: 440, minimum: 415, maximum: 466, unit: 'hz', displayPriority: 100,
      comment: 'The pitch of A4. Change it if your band tunes to something other than A = 440 Hz.' },
    { symbol: 'display', name: 'Display', default: 0, minimum: 0, maximum: 1, displayPriority: 90,
      scalePoints: choices(['Needle', 'Strobe']) },
    { symbol: 'mute', name: 'Mute', default: 0, minimum: 0, maximum: 1, displayPriority: 95,
      scalePoints: choices(['Off', 'On']),
      comment: 'Silences the output, so you can tune on stage.' },
    { symbol: 'range', name: 'Range', default: 1, minimum: 0, maximum: 1, displayPriority: 80,
      scalePoints: choices(['Low (bass)', 'Normal']),
      comment: 'Low lowers the lowest note it can find from 31 Hz to 23 Hz, for bass and low tunings.' }
  ],
  readings: ['note', 'cents', 'hz', 'confidence']
}
