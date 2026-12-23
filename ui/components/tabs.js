// ui/components/tabs.js
//
// A row of tabs over panels, one shown at a time, for an editor too tall to
// show whole: a host may cap a frame's height, and Jiggy does at 900 px. Every
// panel stays in the page, so its controls keep up with the host while hidden.
// Follows the ARIA tabs pattern: Tab reaches the chosen tab alone, the arrow
// keys, Home and End move between tabs, and moving to one shows its panel.
// Returns `panels`, one element for each name, to fill in, and `show(index)`.
jig.components.tabs = (title, names, into = jig.$('view')) => {
  const id = (part, i) => `${part}-${title.toLowerCase().replace(/\W+/g, '-')}-${i}`
  function show (index) {
    tabs.forEach((tab, i) => {
      tab.setAttribute('aria-selected', String(i === index))
      tab.setAttribute('tabindex', i === index ? '0' : '-1')
      panels[i].hidden = i !== index
    })
  }
  function keydown (event, i) {
    const last = names.length - 1
    const to = { ArrowRight: i === last ? 0 : i + 1, ArrowLeft: i === 0 ? last : i - 1, Home: 0, End: last }[event.key]
    if (to === undefined || event.ctrlKey || event.altKey || event.metaKey) return
    event.preventDefault()
    show(to)
    tabs[to].focus()
  }
  const tabs = names.map((name, i) => jig.el('button', {
    type: 'button', role: 'tab', id: id('tab', i), 'aria-controls': id('panel', i),
    onclick: () => show(i), onkeydown: event => keydown(event, i)
  }, name))
  const panels = names.map((_, i) => jig.el('div', { role: 'tabpanel', id: id('panel', i), 'aria-labelledby': id('tab', i) }))
  into.append(jig.el('div', { class: 'tabs', role: 'tablist', 'aria-label': title }, ...tabs), ...panels)
  show(0)
  return { tabs, panels, show }
}
