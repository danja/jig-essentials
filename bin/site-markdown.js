// bin/site-markdown.js
//
// Markdown to HTML for the site. Tables carry what a narrow screen needs: each
// cell knows its column's name, so site.css can lay a row out as a labelled
// block. That layout takes away a table's meaning for assistive technology in
// some browsers, so the roles are written out.
import { Marked } from 'marked'
import hljs from 'highlight.js'
import { turtle } from '../../jig-spec/bin/highlight-turtle.js'

hljs.registerLanguage('turtle', turtle)
hljs.registerAliases(['ttl'], { languageName: 'turtle' })

const ESCAPES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }
export const escape = value => String(value).replace(/[&<>"]/g, c => ESCAPES[c])

/** A table from cells already in HTML; `labels` are the headings as plain text. */
export function table (headings, rows, labels = headings) {
  const head = headings.map(h => `<th role="columnheader" scope="col">${h}</th>`).join('')
  // One wrapper per cell: beside its label, loose text and code would each become a grid item.
  const wrap = cell => cell && `<div>${cell}</div>`
  const body = rows.map(cells => `<tr role="row">${cells.map((cell, i) =>
    `<td role="cell" data-label="${escape(labels[i])}">${wrap(cell)}</td>`).join('')}</tr>`).join('\n')
  // Focusable, so a table still wider than its place can be scrolled by key.
  return `<div class="table" tabindex="0" role="region" aria-label="Table: ${escape(labels.filter(Boolean).join(', '))}"><table role="table">
<thead role="rowgroup"><tr role="row">${head}</tr></thead>
<tbody role="rowgroup">
${body}
</tbody></table></div>\n`
}

const marked = new Marked({
  gfm: true,
  renderer: {
    html: token => escape(token.text),
    code ({ text, lang }) {
      const language = (lang || '').split(/\s+/)[0].toLowerCase()
      const known = language && hljs.getLanguage(language)
      const body = known ? hljs.highlight(text, { language }).value : escape(text)
      return `<pre tabindex="0"><code class="hljs${known ? ` language-${language}` : ''}">${body}</code></pre>\n`
    },
    table ({ header, rows }) {
      const inline = cell => this.parser.parseInline(cell.tokens)
      const plain = cell => cell.text.replace(/[*_`]/g, '')
      return table(header.map(inline), rows.map(row => row.map(inline)), header.map(plain))
    }
  }
})

export const markdown = text => marked.parse(text)
