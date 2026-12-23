// plugins/jigmeter/plugin.js
//
// What JigMeter is; bin/generate.js makes the profile, src/params.rs, the
// processor and, with ui/view.js, the editor from it. Readings are listed in
// the order src/lib.rs writes them. Levels are linear amplitude, loudness is
// LUFS, range is LU; -inf means nothing measured yet, and NaN correlation
// means silence.
import { dots } from '../../bin/stages.js'

export default {
  name: 'jigmeter',
  label: 'JigMeter',
  comment: 'Measures what passes through without changing it: true peak per channel, momentary, short-term and integrated loudness to EBU R128, loudness range, RMS and stereo correlation, against a loudness target you choose.',
  cautions: [
    'The readings are drawn by the plugin\'s own editor. The generated panel shows only Reset and Target.'
  ],
  ports: [
    { symbol: 'reset', name: 'Reset', default: 0, minimum: 0, maximum: 1, trigger: true,
      comment: 'Press to start measuring again: integrated loudness, range and the held maximums restart.' },
    { symbol: 'target', name: 'Target', default: 0, minimum: 0, maximum: 3,
      scalePoints: [
        { label: '-14 LUFS (streaming)', value: 0 },
        { label: '-16 LUFS (podcast)', value: 1 },
        { label: '-23 LUFS (EBU R128)', value: 2 },
        { label: '-24 LUFS (ATSC A/85)', value: 3 }
      ],
      comment: 'The integrated loudness you are aiming for. The editor shows how far the programme is from it.' }
  ],
  readings: ['peak_left', 'peak_right', 'true_peak_max', 'momentary', 'short_term', 'integrated',
    'range', 'momentary_max', 'correlation', 'rms_left', 'rms_right', 'sample_peak_max',
    ...dots]
}
