// Tests of what scripts/check-in-container mounts, with a `docker` made up here that says what it is
// asked and holds the check container's image.

import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'check-in-container-')))
after(() => fs.rmSync(dir, { recursive: true }))
const [bin, checkout, worktree] = ['bin', 'checkout', 'worktree'].map((name) =>
  path.join(dir, name),
)

const RECIPE = 'container/check.Dockerfile'
const SCRIPT = 'scripts/check-in-container'
const recipe = createHash('sha256').update(fs.readFileSync(RECIPE)).digest('hex')
fs.mkdirSync(bin)
fs.writeFileSync(
  path.join(bin, 'docker'),
  `#!/bin/sh
case "$1 $2" in
"image inspect") echo '${recipe}' ;;
*) printf '%s\\n' "$@" ;;
esac
`,
  { mode: 0o755 },
)

// A checkout with the script in it, and a worktree linked to it.
for (const file of [RECIPE, SCRIPT]) {
  fs.mkdirSync(path.join(checkout, path.dirname(file)), { recursive: true })
  fs.copyFileSync(file, path.join(checkout, file))
}
const git = (...args) =>
  execFileSync('git', ['-c', 'user.name=someone', '-c', 'user.email=someone@example', ...args], {
    cwd: checkout,
    env: { PATH: process.env.PATH, GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1' },
  })
git('init', '--quiet')
git('add', '.')
git('commit', '--quiet', '--message', 'a commit')
git('worktree', 'add', '--quiet', '--detach', worktree)

/** What the script mounts in the container it starts for the checkout `at`. */
function mounts(at) {
  const PATH = `${bin}:${process.env.PATH}`
  const env = { ...process.env, PATH }
  const asked = execFileSync(path.join(at, SCRIPT), ['true'], { env, encoding: 'utf8' }).split('\n')
  return asked.filter((_, at) => asked[at - 1] === '-v')
}

test('a linked worktree has the repository it is of beside it, to read alone', () => {
  const repository = path.join(checkout, '.git')
  assert.ok(mounts(worktree).includes(`${worktree}:${worktree}`))
  assert.ok(mounts(worktree).includes(`${repository}:${repository}:ro`))
})

test('a checkout, which holds its repository, has nothing mounted beside it', () => {
  assert.ok(mounts(checkout).includes(`${checkout}:${checkout}`))
  assert.ok(!mounts(checkout).some((mount) => mount.startsWith(`${checkout}/`)))
})
