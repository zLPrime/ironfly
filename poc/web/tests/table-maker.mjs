// Checks how the table maker's page compares two tables and splits resources, and that `rows.js` takes what it sends.
// It runs in the image of `sof-js`, as that has Node.js:
//
//   docker run --rm --volume ./poc/web:/web:ro --entrypoint node ironfly-sof-js /web/tests/table-maker.mjs

import { deepEqual } from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'

const read = name => readFileSync(new URL(`../src/${name}`, import.meta.url), 'utf8')
const script = read('table-maker.html').split('<script>\n')[1].split('</script>')[0]
const page = { getElementById: () => ({ classList: { toggle() {} } }), addEventListener() {} }
const nothing = async () => ({ ok: false, text: async () => 'not here' })
const { compare, parse, split } = new Function('document', 'fetch', 'setTimeout',
  `${read('site.js')}${script}; return { compare, parse, split }`)(page, nothing, () => {})

// Each table as NDJSON. An `x` is a marked cell, and rows are separated by a space.
function check(what, ours, theirs, count, ourMarks, theirMarks) {
  const [a, b] = [ours, theirs].map(rows => rows.map(parse))
  const marks = compare(a, b, [...new Set([...a, ...b].flatMap(Object.keys))])
  const text = rows => rows.map(row => row.map(cell => cell ? 'x' : '-').join('')).join(' ')
  deepEqual([marks.count, text(marks.ours), text(marks.theirs)], [count, ourMarks, theirMarks], what)
}

check('rows and columns in any order, numbers by value', ['{"a":1.50,"b":"x"}', '{"a":2,"b":"y"}'], ['{"b":"y","a":2}', '{"b":"x","a":1.5}'], 0, '-- --', '-- --')
check('a text is no number', ['{"a":"1"}'], ['{"a":1}'], 1, 'x', 'x')
check('a missing cell is no null', ['{"a":1,"b":null}'], ['{"a":1}'], 1, '-x', '-x')
check('a row too many', ['{"a":1}', '{"a":1}'], ['{"a":1}'], 1, '- x', '-')
check('the most similar row', ['{"a":1,"b":2,"c":3}', '{"a":7,"b":8,"c":9}'], ['{"a":7,"b":8,"c":0}'], 2, 'xxx --x', '--x')
check('three cells of four', ['{"a":1,"b":2,"c":3,"d":4}', '{"a":5,"b":6,"c":7,"d":4}'], ['{"a":5,"b":0,"c":0,"d":0}', '{"a":1,"b":0,"c":0,"d":0}'], 6, '-xxx -xxx', '-xxx -xxx')

// Two `forEach` beside each other: `sof-js` has the rows in another order.
const cross = (n, cell) => Array.from({ length: n * n }, (_, i) => cell(Math.floor(i / n), i % n))
for (const n of [3, 20, 60]) {
  const ours = cross(n, (a, b) => `{"a":${a},"b":${b},"c":"x","d":1}`)
  check(`${n * n} rows with one differing cell`, ours, cross(n, (b, a) => `{"a":${a},"b":${b},"c":null,"d":1}`), n * n,
    ours.map(() => '--x-').join(' '), ours.map(() => '--x-').join(' '))
  check(`${n * n} rows with two`, ours, cross(n, (b, a) => `{"a":${a},"b":${b},"c":null,"d":2}`), 2 * n * n,
    ours.map(() => '--xx').join(' '), ours.map(() => '--xx').join(' '))
}

deepEqual(split('{"a":1}\r\n\n{"b":2}\n').length, 2)
for (const one of ['{\n  "a": 1\n}\n', '{"a":1}\n', '']) deepEqual(split(one), [one])

// U+2028 is a line break in some places, but allowed in JSON.
const request = {
  view: '{"resource":"Patient","select":[{"column":[{"name":"text","path":"name.text"}]}]}',
  resources: ['{"resourceType":"Patient","name":[{"text":"A\u2028B"}]}', '{"resourceType":"Patient"}'],
}
const input = `${JSON.stringify(request)}\n${JSON.stringify({ view: '{', resources: [] })}`
const answers = execFileSync('node', ['/sof-js/rows.js'], { input, encoding: 'utf8' }).trimEnd().split('\n').map(line => JSON.parse(line))
deepEqual(answers[0], { rows: [{ text: 'A\u2028B' }, { text: null }] })
deepEqual([answers.length, Object.keys(answers[1])], [2, ['error']])
console.log('ok')
