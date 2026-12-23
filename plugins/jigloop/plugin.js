// plugins/jigloop/plugin.js
//
// What JigLoop is; bin/generate.js makes the profile, src/params.rs, the
// processor and the editor (ui/view.js) from it. design.md says what each port
// is for. The four buttons are triggers, so a host can map a pedal to them.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))
const button = (symbol, name, displayPriority, comment) =>
  ({ symbol, name, default: 0, minimum: 0, maximum: 1, trigger: true, displayPriority, comment })

export default {
  name: 'jigloop',
  label: 'JigLoop',
  comment: 'Records a phrase, repeats it and layers more on top. One button records, closes the loop and overdubs. It can start and end on the song\'s beats or bars, and the last overdub can be undone and brought back.',
  cautions: [
    'What is recorded is not saved with the project. Record the output to a track to keep it.',
    'A loop is up to 60 seconds at 48 kHz (30 at 96 kHz). Recording closes by itself when that is full.'
  ],
  transport: true,
  ports: [
    button('record', 'Record', 100, 'Starts recording, then closes the loop and plays it, then starts and stops overdubbing.'),
    button('play', 'Play or stop', 99, 'Stops the loop, or plays it from its start. While recording, closes the loop and stops.'),
    button('undo', 'Undo', 98, 'Takes away the last overdub, or brings it back. After Clear, brings the loop back.'),
    button('clear', 'Clear', 97, 'Empties the looper.'),
    { symbol: 'sync', name: 'Sync', default: 0, minimum: 0, maximum: 2, displayPriority: 90, scalePoints: choices(['Free', 'Beat', 'Bar']),
      comment: 'Beat and Bar wait for the song\'s next beat or bar to start and to close the loop, and keep the loop with the song. Free acts at once.' },
    { symbol: 'length', name: 'Length', default: 0, minimum: 0, maximum: 5, displayPriority: 89,
      scalePoints: choices(['As played', '1 bar', '2 bars', '4 bars', '8 bars', '16 bars']),
      comment: 'Closes the loop by itself after this long, at the host\'s tempo. As played waits for Record.' },
    { symbol: 'keep', name: 'Keep', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'How much of the old loop stays under each pass of an overdub. Below 100% older layers fade; at 0 an overdub replaces them.' },
    { symbol: 'loop_level', name: 'Loop level', default: 0, minimum: -60, maximum: 6, unit: 'db', displayPriority: 79,
      comment: 'The level of the loop beside the input. At -60 it is silent.' },
    { symbol: 'monitor', name: 'Hear input', default: 1, minimum: 0, maximum: 1, displayPriority: 78, scalePoints: choices(['Off', 'On']),
      comment: 'Off on a send, where the input is already heard.' },
    output({ displayPriority: 30 })
  ],
  readings: ['state', 'waiting', 'overdub', 'position', 'length', 'undo', ...Array.from({ length: 128 }, (_, i) => `wave${i}`)]
}
