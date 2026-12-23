// plugins/jigloop/ui/view.js
//
// JigLoop as a pedal: one large button that says what pressing it will do now,
// the others when there is something for them to do, a sentence for what is
// happening, and the loop's picture with the place it is playing.
const W = 640
const H = 120
const WAVE = 128
const [EMPTY, RECORDING, PLAYING, STOPPED] = [0, 1, 2, 3]
const view = jig.$('view')
const controls = jig.components.controls

const button = (symbol, className = '') => jig.el('button', { type: 'button', class: className, onclick: () => jig.trigger(symbol) })
const record = button('record', 'record')
const play = button('play')
const undo = button('undo')
const clear = button('clear')
clear.textContent = 'Clear'
const says = jig.el('p', { class: 'says', role: 'status' })
const time = jig.el('p')
view.append(jig.el('div', { class: 'pedals', role: 'group', 'aria-label': 'Looper' }, record, play, undo, clear), says)

const wave = jig.svg('path', { fill: '#4f79b8', 'aria-hidden': 'true' })
const head = jig.svg('line', { y1: 0, y2: H, stroke: '#e6e8eb', 'stroke-width': 2, 'aria-hidden': 'true' })
const picture = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': 'The loop' }, wave, head)
view.append(picture, time)

controls('Timing', ['sync', 'length'])
controls('Sound', ['keep', 'loop_level', 'monitor', 'output'])

/** Write only a change, or a screen reader is told the same thing ten times a second. */
const write = (node, text) => { if (node.textContent !== text) node.textContent = text }
/** A button that goes while it has the focus passes it to Record, which is always there. */
function show (node, on) {
  if (node.hidden === !on) return
  if (!on && globalThis.document?.activeElement === node) record.focus()
  node.hidden = !on
}

function draw () {
  const get = name => jig.reading(name) || 0
  const [state, waiting, overdub, undone] = [get('state'), get('waiting') > 0, get('overdub') > 0, get('undo')]
  const when = jig.params.sync >= 1.5 ? 'the next bar' : 'the next beat'
  write(record, waiting
    ? 'Do not wait'
    : ['Record', 'Close the loop', overdub ? 'Stop overdubbing' : 'Overdub', 'Play and overdub'][state])
  write(play, state === STOPPED ? 'Play' : 'Stop')
  write(undo, ['Undo', 'Undo overdub', 'Bring overdub back', 'Undo clear'][undone])
  show(play, state !== EMPTY)
  show(undo, undone > 0)
  show(clear, state !== EMPTY)
  write(says, waiting
    ? `Waiting for ${when} to ${state === RECORDING ? 'close the loop' : state === EMPTY ? 'record' : 'play'}.`
    : ['Empty.', 'Recording.', overdub ? 'Overdubbing.' : 'Playing.', 'Stopped.'][state])
  const length = get('length')
  const at = get('position')
  write(time, state === EMPTY
    ? 'Press Record, play a phrase, and press again where it should repeat.'
    : state === RECORDING
      ? `${length.toFixed(1)} seconds so far`
      : `${(at * length).toFixed(1)} of ${length.toFixed(1)} seconds`)
  let [top, bottom] = ['', '']
  for (let i = 0; i < WAVE; i++) {
    const x = (i + 0.5) / WAVE * W
    const tall = Math.max(0.5, Math.min(1, get(`wave${i}`)) * H / 2)
    top += `L${x.toFixed(1)},${(H / 2 - tall).toFixed(1)}`
    bottom = `L${x.toFixed(1)},${(H / 2 + tall).toFixed(1)}${bottom}`
  }
  wave.setAttribute('d', state === PLAYING || state === STOPPED ? `M0,${H / 2}${top}L${W},${H / 2}${bottom}Z` : '')
  head.setAttribute('x1', (at * W).toFixed(1))
  head.setAttribute('x2', (at * W).toFixed(1))
  head.setAttribute('display', state === PLAYING ? 'inline' : 'none')
}
jig.onParam.push(draw)
jig.onReadings.push(draw)
draw()
