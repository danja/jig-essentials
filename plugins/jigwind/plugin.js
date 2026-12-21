// plugins/jigwind/plugin.js
//
// What JigWind is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. design.md says what each port is for.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigwind',
  label: 'JigWind',
  kind: 'instrument',
  comment: 'Wind instruments played by breath: reed (clarinet, saxophone), lip-reed (trumpet) and flute models. Breath and expression come from a breath controller, MPE, the mod wheel or velocity, so phrases swell and fade like a real player\'s.',
  cautions: ['With Breath source set to a controller, a note makes no sound until that controller is raised.'],
  tailFrames: 48000,
  ports: [
    { symbol: 'model', name: 'Model', default: 0, minimum: 0, maximum: 3, displayPriority: 100,
      scalePoints: choices(['Clarinet', 'Saxophone', 'Trumpet', 'Flute']), comment: 'Reed, a harder reed, lip-reed or jet.' },
    { symbol: 'breath_source', name: 'Breath source', default: 0, minimum: 0, maximum: 3, displayPriority: 99,
      scalePoints: choices(['Velocity', 'Breath (CC 2)', 'Mod wheel', 'Pressure']), comment: 'What controls the breath during a note.' },
    { symbol: 'pressure', name: 'Pressure', default: 60, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 98,
      comment: 'Scales the breath. High values overblow.' },
    { symbol: 'embouchure', name: 'Embouchure', default: 100, minimum: 80, maximum: 120, unit: 'pc', displayPriority: 97,
      comment: 'The tension of the lips or reed against the bore.' },
    { symbol: 'tone', name: 'Tone', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 96, comment: 'Opens the bell for a brighter sound.' },
    { symbol: 'noise', name: 'Noise', default: 10, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 95, comment: 'Breath noise.' },
    { symbol: 'vibrato', name: 'Vibrato', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 94 },
    { symbol: 'vibrato_rate', name: 'Vibrato rate', default: 5, minimum: 3, maximum: 8, unit: 'hz', displayPriority: 93 },
    { symbol: 'voices', name: 'Voices', default: 1, minimum: 1, maximum: 8, displayPriority: 92,
      comment: 'One is monophonic, and a note played while another is held changes pitch without a new attack.' },
    output({ displayPriority: 30 })
  ],
  readings: ['voices']
}
