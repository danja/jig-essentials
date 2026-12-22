// plugins/jigglue/ui/view.js
//
// JigGlue's reduction meters and the history of the last 24 snapshots. Display
// only: every control is a port, drawn by the host's generated panel (contract
// section 9.2: an editor is never the only way to a port).
jig.meters([
  { label: 'Reduction', reading: 'reduction', kind: 'gain', range: 20 },
  { label: 'In', reading: 'input_peak', kind: 'level', unit: 'dBFS' },
  { label: 'Out', reading: 'output_peak', kind: 'level', unit: 'dBFS' }
])
jig.components.gainHistory({
  bins: 24,
  range: 20,
  label: 'Gain reduction history',
  reading: i => jig.reading(`history${i}`)
})
