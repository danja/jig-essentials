// plugins/jigbeatgen/ui/view.js
//
// JigBeatGen's grid: eight lanes of sixteen steps, the current bar as the
// module will play it, and each cell left to the pattern, locked on or
// forbidden. A click, or Space or Enter, moves a cell on: pattern, then
// locked, then forbidden, then back. Cells go to the module as messages
// (messaging.md 2.4), and the grid draws only what the module reads back.
// The arrow keys move between cells, so the grid is one Tab stop.

const LANES = 8
const STEPS = 16
// Message bytes; plugins/jigbeatgen/src/lib.rs reads them.
const SET_CELL = 0x43
const CLEAR = 0x58
const AUTO = 0
const LOCK = 1
const FORBID = 2
// General MIDI drum names for the notes the styles use.
const DRUMS = {
  35: 'Kick', 36: 'Kick', 37: 'Side stick', 38: 'Snare', 39: 'Clap', 42: 'Closed hat', 44: 'Pedal hat',
  45: 'Low tom', 46: 'Open hat', 47: 'Mid tom', 49: 'Crash', 50: 'High tom', 51: 'Ride', 56: 'Cowbell',
  64: 'Low conga', 70: 'Maracas'
}
const WORDS = ['pattern', 'locked on', 'forbidden']
const MARKS = ['', '+', '×']

const bit = (mask, step) => (Math.round(mask) >> step) & 1
const drum = lane => {
  const note = Math.round(jig.reading(`note_${lane + 1}`))
  return DRUMS[note] ?? (note > 0 ? `Note ${note}` : `Lane ${lane + 1}`)
}
const cell = (lane, step) => bit(jig.reading(`locks_${lane + 1}`), step) ? LOCK
  : bit(jig.reading(`forbids_${lane + 1}`), step) ? FORBID : AUTO

const grid = jig.el('div', { class: 'beat-grid', role: 'group', 'aria-label': 'Pattern grid, current bar' })
const where = jig.el('p', { class: 'hint', 'aria-live': 'off' })
const clear = jig.el('button', { type: 'button', onclick: () => jig.relay(new Uint8Array([CLEAR])) }, 'Clear all locks')
jig.$('view').append(grid, where,
  jig.el('p', { class: 'hint' }, 'Each cell: click, Space or Enter to lock it on (+), forbid it (×), or leave it to the pattern. Arrow keys move between cells.'),
  clear)

const names = []
const buttons = []
let focused = [0, 0]

function move (lane, step) {
  focused = [(lane + LANES) % LANES, (step + STEPS) % STEPS]
  for (const row of buttons) for (const b of row) b.setAttribute('tabindex', '-1')
  const b = buttons[focused[0]][focused[1]]
  b.setAttribute('tabindex', '0')
  b.focus()
}

for (let lane = 0; lane < LANES; lane++) {
  const name = jig.el('span', { class: 'lane-name' })
  const row = jig.el('div', { class: 'lane' }, name)
  const cells = []
  for (let step = 0; step < STEPS; step++) {
    const b = jig.el('button', {
      type: 'button',
      class: step % 4 === 0 ? 'cell beat' : 'cell',
      tabindex: lane === 0 && step === 0 ? '0' : '-1',
      onclick: () => jig.relay(new Uint8Array([SET_CELL, lane, step, (cell(lane, step) + 1) % 3])),
      onkeydown: event => {
        const keys = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [-1, 0], ArrowDown: [1, 0] }
        const by = keys[event.key]
        if (event.key === 'Home') move(lane, 0)
        else if (event.key === 'End') move(lane, STEPS - 1)
        else if (by) move(lane + by[0], step + by[1])
        else return
        event.preventDefault()
      }
    })
    row.append(b)
    cells.push(b)
  }
  grid.append(row)
  names.push(name)
  buttons.push(cells)
}

function draw () {
  const now = Math.round(jig.reading('step'))
  const show = Number.isFinite(now) && !jig.reducedMotion()
  for (let lane = 0; lane < LANES; lane++) {
    const name = drum(lane)
    names[lane].textContent = name
    const hits = jig.reading(`hits_${lane + 1}`)
    for (let step = 0; step < STEPS; step++) {
      const b = buttons[lane][step]
      const state = cell(lane, step)
      const plays = bit(hits, step) === 1
      b.textContent = MARKS[state]
      b.setAttribute('aria-label', `${name}, step ${step + 1}: ${WORDS[state]}, ${plays ? 'plays' : 'silent'} this bar`)
      b.className = ['cell', step % 4 === 0 ? 'beat' : '', plays ? 'hit' : '', state === LOCK ? 'lock' : '',
        state === FORBID ? 'forbid' : '', show && step === now ? 'now' : ''].filter(Boolean).join(' ')
    }
  }
  const bar = jig.reading('bar')
  where.textContent = Number.isFinite(bar) && Number.isFinite(now) ? `Bar ${Math.round(bar) + 1}, step ${now + 1}.` : ''
}

jig.onReadings.push(draw)
jig.onReducedMotion(draw)
