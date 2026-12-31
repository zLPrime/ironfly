// `rows.js` as a service for the website: `POST /` with {"view":"…","resources":["…"]} in one line, both as text.
// The answer is that of `rows.js`, or with the status 422 why there is none. Nothing is logged, as an error can quote the input.

import { spawn } from 'node:child_process'
import { createServer } from 'node:http'

createServer((request, response) => {
  // A process for each request, as a view can keep it busy forever, or use up its memory.
  const rows = spawn(process.execPath, ['/sof-js/rows.js'], { stdio: ['pipe', 'pipe', 'ignore'] })
  const parts = []
  rows.stdout.on('data', part => parts.push(part))
  rows.on('error', () => {}) // `close` follows.
  rows.on('close', code => {
    response.statusCode = code === 0 ? 200 : 422
    response.end(code === 0 ? Buffer.concat(parts) : 'ended without an answer, such as when it has too little memory')
  })
  rows.stdin.on('error', () => {}) // It has ended before it read everything.
  request.pipe(rows.stdin)
  // The website has given up, or its visitor has left.
  response.on('close', () => rows.kill('SIGKILL'))
}).listen(8080)
