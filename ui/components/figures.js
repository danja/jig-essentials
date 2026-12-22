// ui/components/figures.js
//
// Named readings as text, with an optional note beside each value. This is the
// accessible alternative to any graph: no reading is carried by colour or bars.
jig.components.figures = (terms, into = jig.$('view')) => {
  const list = jig.el('dl')
  const rows = Object.fromEntries(terms.map(term => {
    const value = jig.el('span', {}, '—')
    const note = jig.el('span', { class: 'note' })
    list.append(jig.el('dt', {}, term), jig.el('dd', {}, value, ' ', note))
    return [term, { value, note }]
  }))
  into.append(list)
  return {
    list,
    rows,
    show (term, text, note = '') {
      const row = rows[term]
      if (!row) return
      row.value.textContent = text
      row.note.textContent = note
    }
  }
}
