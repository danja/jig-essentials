// bin/site.js
//
// Copied to the published site. Every page works without it: the search box
// and the copy button are hidden in the HTML and shown here.
const form = document.querySelector('.finder')
if (form) {
  const input = form.querySelector('input')
  const found = document.getElementById('found')
  const chips = document.querySelector('.chips')
  const items = [...document.querySelectorAll('[data-search]')]
  const groups = [...document.querySelectorAll('[data-group]')]
  const apply = () => {
    const words = input.value.toLowerCase().split(/\s+/).filter(Boolean)
    for (const item of items) item.hidden = !words.every(word => item.dataset.search.includes(word))
    for (const group of groups) {
      const shown = group.querySelectorAll('[data-search]:not([hidden])').length
      const count = group.querySelector('.count')
      group.hidden = !shown
      if (count) count.textContent = shown
    }
    // Out of the way, so that on a phone the matches come straight after the box.
    chips.hidden = words.length > 0
    const count = items.filter(item => item.matches('.card') && !item.hidden).length
    found.textContent = !words.length ? '' : count ? `${count} plugin${count === 1 ? '' : 's'}` : 'No plugin matches. Try one word.'
  }
  form.hidden = false
  form.addEventListener('submit', event => event.preventDefault())
  input.addEventListener('input', apply)
  // A browser going back restores the text without an input event.
  window.addEventListener('pageshow', apply)
}

for (const button of document.querySelectorAll('[data-copy]')) {
  if (!navigator.clipboard) continue
  const label = button.textContent
  button.hidden = false
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(document.getElementById(button.dataset.copy).textContent)
      button.textContent = 'Copied'
    } catch { button.textContent = 'Could not copy' }
    setTimeout(() => { button.textContent = label }, 2000)
  })
}

// The sidebar scrolls by itself on a wide screen; bring the page's own entry into it.
const bar = document.querySelector('.sidebar')
const here = bar.querySelector('nav [aria-current]')
if (here && bar.scrollHeight > bar.clientHeight) bar.scrollTop = here.offsetTop - bar.clientHeight / 2
