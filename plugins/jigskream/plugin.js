// plugins/jigskream/plugin.js
//
// What JigSkream is; bin/generate.js makes the profile, src/params.rs, the
// processor and, with ui/view.js, the editor. design.md says what each port is
// for. The movement's lengths are in src/lib.rs (BEATS), in this order.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigskream',
  label: 'JigSkream',
  comment: 'Turns a bass into a talking dubstep growl. A screaming, saturated filter feeds a mouth that moves between vowels in time with the music, with throaty FM, heavy squeeze and a clean sub underneath. Play it one note at a time. With Growl at 0 it is the scream filter alone.',
  cautions: ['High Resonance and Scream ring loudly. Put a limiter after it before turning things up.'],
  midi: true,
  transport: true,
  latencyFrames: 37,
  ports: [
    { symbol: 'growl', name: 'Growl', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 100,
      comment: 'How much of the talking stage there is. At 0 only the scream filter is left.' },
    { symbol: 'vowel_from', name: 'Vowel from', default: 0, minimum: 0, maximum: 100, displayPriority: 99,
      comment: 'The vowel each movement starts at: OO 0, OH 25, AH 50, EH 75, EE 100.' },
    { symbol: 'vowel_to', name: 'Vowel to', default: 100, minimum: 0, maximum: 100, displayPriority: 98,
      comment: 'The vowel each movement goes to, on the same scale.' },
    { symbol: 'talk_length', name: 'Talk length', default: 6, minimum: 0, maximum: 9, displayPriority: 97,
      scalePoints: choices(['1 bar', '1/2', '1/4 dotted', '1/4', '1/8 dotted', '1/4 triplet', '1/8', '1/8 triplet', '1/16', '1/32']),
      comment: 'How long one movement of the mouth takes, at the host\'s tempo. A bar is four quarter notes.' },
    { symbol: 'talk_shape', name: 'Talk shape', default: 0, minimum: 0, maximum: 5, displayPriority: 96,
      scalePoints: choices(['Sine', 'Open', 'Close', 'Snap', 'Gate', 'Random']),
      comment: 'How the mouth travels. Snap opens fast and closes slowly; Random picks a new vowel each time.' },
    { symbol: 'talk_start', name: 'Talk starts', default: 0, minimum: 0, maximum: 1, displayPriority: 95,
      scalePoints: choices(['Each note', 'Song beat']),
      comment: 'Each note restarts the movement when a note is heard, or arrives as MIDI. Song beat locks it to the song\'s position.' },
    { symbol: 'throat', name: 'Throat', default: 45, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 90,
      comment: 'Roughens the voice with the note\'s own pitch. Above 50% a rattle an octave down joins in.' },
    { symbol: 'smash', name: 'Smash', default: 70, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 89,
      comment: 'Squeezes the body and the edge to one level: louder, denser and less dynamic.' },
    { symbol: 'mouth_size', name: 'Mouth size', default: 0, minimum: -12, maximum: 12, unit: 'semitone12TET', displayPriority: 88,
      comment: 'Below 0 a monster, above 0 a gremlin. The pitch of the note does not change.' },
    { symbol: 'sub', name: 'Sub', default: 80, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 87,
      comment: 'The clean low end of the input, below 110 Hz, kept out of the distortion.' },
    { symbol: 'input', name: 'Input', default: 0, minimum: -24, maximum: 24, unit: 'db', displayPriority: 80,
      comment: 'Gain into the scream filter. More of it saturates harder.' },
    { symbol: 'cutoff', name: 'Cutoff', default: 7100, minimum: 20, maximum: 20000, unit: 'hz', logarithmic: true, displayPriority: 79,
      comment: 'Where the scream filter closes.' },
    { symbol: 'scream', name: 'Scream', default: 46.5, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 78,
      comment: 'How close to Cutoff the feedback is kept. Higher is thinner and more piercing.' },
    { symbol: 'resonance', name: 'Resonance', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 77,
      comment: 'The peak at Cutoff, and how much is fed back.' },
    { symbol: 'track', name: 'Track', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 76,
      comment: 'Puts some of the input into the feedback, which pulls the ringing towards the note.' },
    { symbol: 'morph', name: 'Morph', default: 0, minimum: -100, maximum: 100, unit: 'pc', displayPriority: 75,
      comment: 'Above 0 the filter turns from low-pass to high-pass as Cutoff rises; below 0, the other way round. At 0 it is a low-pass.' },
    { symbol: 'oversampling', name: 'Oversampling', default: 0, minimum: 0, maximum: 1, displayPriority: 20,
      scalePoints: choices(['2x', '4x']),
      comment: 'Runs everything at a higher rate so the distortion does not fold back as aliasing. Higher uses more processor.' },
    mix({ displayPriority: 50, comment: 'Blend with the unprocessed signal.' }),
    output({ displayPriority: 30, default: -6 })
  ],
  // The editor is ui/view.js. `mouth` is where the mouth is now, 0 to 100 on the vowels' scale.
  readings: ['mouth']
}
