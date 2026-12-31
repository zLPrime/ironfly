// Answers each line of the input with a line:
//
//   {"view":{…},"resources":[{…}]}   ->   {"rows":[{"id":"23"}]} or {"error":"…"}
//
// The view and each resource can also be a text with its JSON, as the website sends them.

import { evaluate } from './src/index.js'

// The library logs a few things, which would be between the answers.
console.log = console.error

// Not `node:readline`: it also ends a line at U+2028, which JSON allows in a text.
let start = []
process.stdin.setEncoding('utf8')
for await (const part of process.stdin) {
  const [end, ...more] = part.split('\n')
  start.push(end)
  for (const next of more) {
    write(start.join(''))
    start = [next]
  }
}
if (start.join('')) write(start.join(''))

function write(line) {
  process.stdout.write(JSON.stringify(answer(line)) + '\n')
}

function answer(line) {
  try {
    const request = JSON.parse(line)
    const [view, ...resources] = [request.view, ...request.resources].map(json => (typeof json === 'string' ? JSON.parse(json) : json))
    // The library doesn't take Bundles apart. Its server does, one level deep: `flattenResources` in `src/server/operations.js`.
    const parts = view.resource === 'Bundle' ? resources
      : resources.flatMap(r => (r.resourceType === 'Bundle' ? (r.entry ?? []).map(e => e.resource).filter(Boolean) : r))
    // `false`: with `true`, as in its own tests, each column needs a `type`.
    return { rows: evaluate(view, parts, false) }
  } catch (error) {
    // Some of what it throws is only a text.
    return { error: String(error?.message ?? error) }
  }
}
