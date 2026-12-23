// plugins/jigstereo/ui/view.js
//
// What leaves JigStereo: a goniometer, the correlation with what it means for
// mono, and the balance. Display only: every control is a port in the host's
// panel.
jig.components.goniometer()
const figures = jig.components.figures(['Correlation', 'Balance'])

jig.onReadings.push(() => {
  const c = jig.reading('correlation')
  figures.show('Correlation', jig.minus(c.toFixed(2)),
    c < 0 ? 'out of phase: mono will cancel' : c > 0.95 ? 'close to mono' : '')
  const b = jig.reading('balance')
  figures.show('Balance', Math.abs(b) < 0.05 ? 'even' : `${Math.abs(b).toFixed(1)} dB`,
    Math.abs(b) < 0.05 ? '' : `${b > 0 ? 'right' : 'left'} is louder`)
})
