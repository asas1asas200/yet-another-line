// Tests of scripts/build-container's options, with a `docker` made up here that writes down what it
// is asked and holds the images it is told.

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'check-container-'))
after(() => fs.rmSync(dir, { recursive: true }))
const said = path.join(dir, 'said')
fs.writeFileSync(
  path.join(dir, 'docker'),
  `#!/bin/sh
echo "$*" >>'${said}'
case "$1 $2" in
"image inspect") [ -n "$RECIPE" ] && echo "$RECIPE" ;;
"pull "*) [ -z "$REFUSED" ] ;;
esac
`,
  { mode: 0o755 },
)

/** What `docker` was asked by the script with `args`, but for its looks, and how the script ended. */
function asked(args, env = {}) {
  fs.writeFileSync(said, '')
  const PATH = `${dir}:${process.env.PATH}`
  const { YA_LINE_BUILD_EXTRA_CA, ...own } = process.env
  const run = spawnSync('scripts/build-container', args, { env: { ...own, PATH, ...env } })
  const lines = fs.readFileSync(said, 'utf8').split('\n').filter(Boolean)
  return { status: run.status, lines: lines.filter((line) => !line.startsWith('image inspect')) }
}

const recipe = createHash('sha256').update(fs.readFileSync('container/Dockerfile')).digest('hex')

test('a refresh pulls the base again and builds without what Docker kept', () => {
  const { status, lines } = asked(['--refresh'], { RECIPE: recipe })
  assert.equal(status, 0)
  assert.equal(lines.length, 3)
  assert.equal(lines[0], 'pull ubuntu:22.04')
  assert.equal(lines[1], 'tag ubuntu:22.04 ya-line-base:22.04')
  assert.match(lines[2], /^build .*--no-cache .*-t ya-line-build:22.04 /)
})

test('a refresh whose pull is refused builds on the base there is', () => {
  const { status, lines } = asked(['--refresh'], { RECIPE: recipe, REFUSED: 'yes' })
  assert.equal(status, 0)
  assert.deepEqual(
    lines.map((line) => line.split(' ')[0]),
    ['pull', 'build'],
  )
})

test('an image of the same recipe is left alone when asked to, and one of another is built', () => {
  assert.deepEqual(asked(['--if-stale'], { RECIPE: recipe }), { status: 0, lines: [] })
  const { status, lines } = asked(['--if-stale'], { RECIPE: 'another' })
  assert.equal(status, 0)
  assert.equal(lines.length, 1)
  assert.match(lines[0], /^build /)
  assert.doesNotMatch(lines[0], /--no-cache/)
})

test('an option the script does not know is refused', () => {
  assert.deepEqual(asked(['--refresh-all']), { status: 2, lines: [] })
})
