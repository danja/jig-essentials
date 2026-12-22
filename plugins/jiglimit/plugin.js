// plugins/jiglimit/plugin.js
//
// What JigLimit is; bin/generate.js makes the profile, src/params.rs, the
// processor and, with ui/view.js, the editor from it. Readings are listed in
// the order src/lib.rs writes them: gain as linear factors, levels as linear
// amplitude, loudness in LUFS (-inf before there is enough to measure).
import { link } from '../../bin/stages.js'

// The editor's gain-reduction history: 24 snapshots at about 10 Hz.
const HISTORY = 24

export default {
  name: 'jiglimit',
  label: 'JigLimit',
  comment: 'A lookahead brickwall limiter that holds true peaks, not only samples, under a ceiling. An optional soft or hard clipper before it, oversampled, takes the sharpest transients first; dither after it prepares 16 or 24-bit delivery.',
  cautions: [
    'Latency follows Lookahead: set it before playing rather than during. The clipper and its oversampling do not change the latency.'
  ],
  // The latency at default settings, which ready reports; the module reports
  // every change after.
  latencyFrames: 140,
  ports: [
    { symbol: 'drive', name: 'Drive', default: 0, minimum: 0, maximum: 24, unit: 'db', displayPriority: 100, comment: 'Gain into the limiter. More drive is more loudness and more limiting.' },
    { symbol: 'ceiling', name: 'Ceiling', default: -1, minimum: -12, maximum: 0, unit: 'db', displayPriority: 95, comment: 'The highest true peak let out, in dBTP. Streaming services ask for -1.' },
    { symbol: 'release', name: 'Release', default: 100, minimum: 1, maximum: 1000, unit: 'ms', logarithmic: true, displayPriority: 90, comment: 'How fast the gain recovers after a peak. Short is louder and can distort low notes; long is cleaner and pumps. Not used when Auto release is on.' },
    { symbol: 'auto_release', name: 'Auto release', default: 0, minimum: 0, maximum: 1, toggled: true, displayPriority: 88, comment: 'Program-dependent release: quick after a transient, slower under sustained limiting, so transients breathe and steady peaks do not pump.' },
    { symbol: 'lookahead', name: 'Lookahead', default: 2, minimum: 1, maximum: 10, unit: 'ms', displayPriority: 40, scalePoints: [{label: '1 ms', value: 1},{label: '2 ms', value: 2},{label: '3 ms', value: 3},{label: '5 ms', value: 5},{label: '10 ms', value: 10}], comment: 'How early the gain starts to fall before a peak. Longer is smoother, and adds latency: the only control that changes it.' },
    link({ displayPriority: 50, comment: 'At 100% both channels take the same reduction, keeping the stereo image; at 0% each is limited alone.' }),
    { symbol: 'clip_mode', name: 'Clipper', default: 0, minimum: 0, maximum: 2, displayPriority: 70, scalePoints: [{label: 'Off', value: 0},{label: 'Soft', value: 1},{label: 'Hard', value: 2}], comment: 'Clip the sharpest peaks before the limiter, so it works less on them.' },
    { symbol: 'clip_level', name: 'Clip above ceiling', default: 2, minimum: 0, maximum: 12, unit: 'db', displayPriority: 65, comment: 'How far above the ceiling the clipper starts. Lower clips more.' },
    { symbol: 'oversampling', name: 'Clipper oversampling', default: 1, minimum: 0, maximum: 2, displayPriority: 30, scalePoints: [{label: '1x', value: 0},{label: '2x', value: 1},{label: '4x', value: 2}], comment: 'Run the clipper at a higher rate so its distortion does not fold back as aliasing.' },
    { symbol: 'dither', name: 'Dither', default: 0, minimum: 0, maximum: 2, displayPriority: 20, scalePoints: [{label: 'Off', value: 0},{label: '24-bit', value: 1},{label: '16-bit', value: 2}], comment: 'Add TPDF dither and round to the delivery word length. Use only on the final export.' },
    { symbol: 'noise_shaping', name: 'Noise shaping', default: 0, minimum: 0, maximum: 1, toggled: true, displayPriority: 10, comment: 'Move the dither noise towards high frequencies, where it is harder to hear.' }
  ],
  readings: ['gain_left', 'gain_right', 'input_peak', 'output_true_peak', 'momentary', 'short_term',
    ...Array.from({ length: HISTORY }, (_, i) => `history${i}`)]
}
