// plugins/jigdrum/ui/view.js
//
// JigDrum as pads: press one to hear it and to shape it. A drum's own five
// settings go to the module as messages and come back in the readings; its
// group's four are ports. The module saves the first with the project.

const { params } = jig
const view = jig.$('view')
const VELOCITY = 100
const ascii = letter => letter.charCodeAt(0)
const [PLAY, SELECT, SET, RESET] = ['P', 'S', 'V', 'R'].map(ascii)
const send = (...bytes) => jig.relay(Uint8Array.from(bytes, b => b & 255))

// The General MIDI names, by the group each drum's ports are in (drum() in src/engine.rs).
const GROUPS = [
  ['kick', 'Kicks', { 35: 'Low kick', 36: 'Kick' }],
  ['snare', 'Snares', { 38: 'Snare', 40: 'Bright snare' }],
  ['hat', 'Closed hats', { 42: 'Closed hat', 44: 'Pedal hat' }],
  ['open', 'Open hat', { 46: 'Open hat' }],
  ['toms', 'Toms', { 41: 'Low floor tom', 43: 'High floor tom', 45: 'Low tom', 47: 'Low-mid tom', 48: 'High-mid tom', 50: 'High tom',
    60: 'High bongo', 61: 'Low bongo', 62: 'Mute conga', 63: 'Open conga', 64: 'Low conga', 65: 'High timbale', 66: 'Low timbale' }],
  ['cym', 'Cymbals', { 49: 'Crash 1', 57: 'Crash 2', 51: 'Ride 1', 59: 'Ride 2', 53: 'Ride bell', 52: 'Chinese', 55: 'Splash' }],
  ['perc', 'Percussion', { 39: 'Clap', 37: 'Rim', 54: 'Tambourine', 56: 'Cowbell', 58: 'Vibraslap', 67: 'High agogo', 68: 'Low agogo',
    69: 'Cabasa', 70: 'Maracas', 71: 'Short whistle', 72: 'Long whistle', 73: 'Short guiro', 74: 'Long guiro', 75: 'Claves',
    76: 'High block', 77: 'Low block', 78: 'Mute cuica', 79: 'Open cuica', 80: 'Mute triangle', 81: 'Open triangle' }]
]
const groupOf = note => GROUPS.find(([, , drums]) => note in drums)
const nameOf = note => groupOf(note)[2][note]

/** Press a pad: hear it, and shape it from now on. */
function press (note) {
  send(SELECT, note)
  send(PLAY, note, VELOCITY)
}
const pads = new Map()
function grid (title, notes, into = view) {
  const box = jig.el('div', { class: 'pads', role: 'group', 'aria-label': title })
  into.append(jig.el('h2', {}, title), box)
  for (const note of notes) {
    let struck = false
    const mark = jig.el('span', { class: 'mark' })
    const pad = jig.el('button', {
      type: 'button', class: 'pad',
      // A mouse plays on the press, as a pad should. A finger may be starting a scroll, so it plays on the tap.
      onpointerdown: event => { if (event.pointerType !== 'touch' && !event.button) { struck = true; press(note) } },
      onclick: () => { if (!struck) press(note); struck = false }
    }, jig.el('span', {}, nameOf(note)), mark)
    box.append(pad)
    pads.set(note, { pad, mark })
  }
}
grid('Kicks and snares', [36, 35, 38, 40, 37, 39])
grid('Hats', [42, 44, 46])
grid('Toms', [41, 43, 45, 47, 48, 50])
grid('Cymbals', [49, 57, 51, 59, 53, 52, 55])
// Folded away, so the settings below stay within reach on a phone.
const more = jig.el('details', {}, jig.el('summary', {}, 'Hand drums and percussion'))
view.append(more)
grid('Hand drums', [60, 61, 62, 63, 64, 65, 66], more)
grid('Percussion', [54, 56, 58, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81], more)
view.append(jig.el('p', { class: 'hint' }, 'Press a pad to hear it and shape it. A dot marks a drum with settings of its own.'))

// The module's steps for each setting, as in src/lib.rs, and how each reads.
const signed = (x, unit, digits) => `${x > 0 ? '+' : ''}${jig.fixed(x, unit, digits)}`
const OWN = [
  { name: 'Tune', low: -48, high: 48, say: v => v === 0 ? 'as the group' : signed(v / 4, 'st', 2) },
  { name: 'Decay', low: -64, high: 64, say: v => v === 0 ? 'as the group' : `${Math.round(100 * 2 ** (v / 32))}%` },
  { name: 'Tone', low: -100, high: 100, say: v => v === 0 ? 'as the group' : `${signed(v, '', 0)}%` },
  { name: 'Level', low: -120, high: 12, say: v => v === 0 ? 'as the group' : signed(v / 2, 'dB') },
  { name: 'Pan', low: -100, high: 100, say: v => v === 0 ? 'its own place' : `${Math.abs(v)}% ${v < 0 ? 'left' : 'right'}` }
]
const selected = () => Math.round(jig.reading('selected')) || 38
const heading = jig.el('h2', {}, '')
const own = jig.el('div', { class: 'controls own', role: 'group' })
view.append(heading, own)
const sliders = OWN.map(({ name, low, high, say }, which) => {
  let held = false
  const value = jig.el('span', { class: 'value', 'aria-hidden': 'true' })
  const input = jig.el('input', {
    type: 'range', min: low, max: high, step: 1, 'aria-label': `This drum's ${name.toLowerCase()}`,
    onpointerdown: () => { held = true },
    onpointerup: () => { held = false },
    onpointercancel: () => { held = false },
    oninput: () => {
      send(SET, selected(), which, Number(input.value))
      show(Number(input.value))
    }
  })
  const show = x => {
    value.textContent = say(x)
    input.setAttribute('aria-valuetext', say(x))
  }
  own.append(jig.el('label', { class: 'control' }, jig.el('span', { class: 'label' }, name), input, value))
  return {
    // The readings follow a tenth of a second behind, so they would pull a held slider back.
    follow (x) {
      if (held) return
      input.value = String(x)
      show(x)
    }
  }
})
view.append(jig.el('div', { class: 'row' },
  jig.el('button', { type: 'button', onclick: () => press(selected()) }, 'Play it'),
  jig.el('button', { type: 'button', onclick: () => send(RESET, selected()) }, 'Put it back')))

const groups = GROUPS.map(([prefix, title]) => {
  const box = jig.el('div')
  view.append(box)
  jig.components.controls(`All of ${title === 'Open hat' ? 'the open hat' : `the ${title.toLowerCase()}`}`,
    [['tune', 'Tune'], ['decay', 'Decay'], ['tone', 'Tone'], ['level', 'Level']].map(([key, label]) => ({ symbol: `${prefix}_${key}`, label })), box)
  return { prefix, box }
})
jig.components.controls('Whole kit', ['kit', 'room', 'drive', 'output', 'main_mix'])

let shown = null
function draw () {
  const note = selected()
  const [prefix] = groupOf(note)
  if (note !== shown) {
    shown = note
    heading.textContent = `Shape ${nameOf(note).toLowerCase()}, note ${note}`
    own.setAttribute('aria-label', `Settings of ${nameOf(note).toLowerCase()} alone`)
    for (const g of groups) g.box.hidden = g.prefix !== prefix
  }
  ;['tune', 'decay', 'tone', 'level', 'pan'].forEach((key, i) => sliders[i].follow(Math.round(jig.reading(`drum_${key}`)) || 0))
  for (const [n, { pad, mark }] of pads) {
    const state = jig.reading(`pad${n}`) || 0
    const edited = state >= 2
    // 46 decibels of fall across the glow, so a tail is seen as well as heard.
    const loud = state - (edited ? 2 : 0)
    pad.style.setProperty?.('--loud', String(Math.max(0, 1 + Math.log10(Math.max(loud, 1e-4)) / 2.3).toFixed(2)))
    pad.setAttribute('aria-pressed', String(n === note))
    pad.setAttribute('aria-label', `${nameOf(n)}, note ${n}${edited ? ', has its own settings' : ''}`)
    mark.textContent = edited ? '●' : ''
  }
}
jig.onReadings.push(draw)
draw()
