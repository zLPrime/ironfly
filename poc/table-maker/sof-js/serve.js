// `rows.js` as a service for the website: `POST /` with {"view":"…","resources":["…"]} in one line, both as text.
// The answer is that of `rows.js`, or with the status 422 why there is none. Nothing is logged, as an error can quote the input.

import { spawn } from 'node:child_process'
import { createServer } from 'node:http'

const SECONDS = 25 // The website gives up after 30.

createServer((request, response) => {
  // A process for each request, as a view can keep it busy forever, or use up its memory.
  const rows = spawn(process.execPath, ['/sof-js/rows.js'], {
    stdio: ['pipe', 'pipe', 'ignore'], timeout: SECONDS * 1000, killSignal: 'SIGKILL',
  })
  const parts = []
  rows.stdout.on('data', part => parts.push(part))
  rows.on('error', () => answer(422, 'could not start'))
  rows.on('close', code => {
    if (code === 0) answer(200, Buffer.concat(parts))
    else answer(422, rows.killed ? `took too long, so it was given up after ${SECONDS} s` : 'ended without an answer, such as when it has too little memory')
  })
  rows.stdin.on('error', () => {}) // It has ended before it read everything.
  request.pipe(rows.stdin)
  // Also if the visitor leaves.
  response.on('close', () => rows.kill('SIGKILL'))

  function answer(status, text) {
    response.statusCode = status
    response.end(text)
  }
}).listen(8080)
