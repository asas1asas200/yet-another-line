import assert from 'node:assert/strict'
import { test } from 'node:test'

import { runParts, taken } from './graph.mjs'

/** Parts named as given, `b < a` waiting for `a`, whose run is noted and ends as `ends` says. */
function parts(names, { ran = [], ends = {} } = {}) {
  return names.map((line) => {
    const [name, after] = line.split(' < ')
    const run = async () => {
      ran.push(name)
      return (await ends[name]?.()) ?? { passed: true }
    }
    return { name, after: after?.split(' ') ?? [], run }
  })
}

test('a part runs once those it waits for passed, and the others beside them', async () => {
  const ran = []
  let release
  const slow = new Promise((resolve) => (release = resolve))
  const ends = {
    slow: () => slow.then(() => ({ passed: true })),
    other: async () => release(),
  }
  const results = await runParts(parts(['slow', 'late < slow', 'other'], { ran, ends }), {
    most: 9,
  })
  assert.deepEqual(ran, ['slow', 'other', 'late'])
  assert.deepEqual(
    [...results.values()].map((result) => result.passed),
    [true, true, true],
  )
})

test('a failed part keeps only those that wait for it from running', async () => {
  const ran = []
  const told = []
  const ends = {
    broken: async () => ({ passed: false }),
    thrown: async () => {
      throw new Error('it broke')
    },
  }
  const names = ['broken', 'next < broken', 'last < next', 'thrown', 'other']
  const results = await runParts(parts(names, { ran, ends }), {
    most: 1,
    told: (part, { passed, waited }) => told.push([part.name, passed, waited]),
  })
  assert.deepEqual(ran, ['broken', 'thrown', 'other'])
  assert.deepEqual(told, [
    ['broken', false, undefined],
    ['next', false, 'broken'],
    ['last', false, 'next'],
    ['thrown', false, undefined],
    ['other', true, undefined],
  ])
  assert.match(results.get('thrown').said, /it broke/)
})

test('a part that pools work of its own takes no place of the others', async () => {
  const ran = []
  let release
  const others = new Promise((resolve) => (release = resolve))
  const ends = {
    pool: () => others.then(() => ({ passed: true })),
    other: async () => release(),
  }
  const [pool, ...rest] = parts(['pool', 'first', 'other'], { ran, ends })
  await runParts([{ ...pool, pools: true }, ...rest], { most: 1 })
  assert.deepEqual(ran, ['pool', 'first', 'other'])
})

test('no more parts run at once than `most`, and none starts after an interrupt', async () => {
  let running = 0
  let highest = 0
  let stopped = false
  const run = async () => {
    highest = Math.max(highest, ++running)
    await new Promise((resolve) => setTimeout(resolve, 5))
    running -= 1
    return { passed: true }
  }
  const four = ['a', 'b', 'c', 'd'].map((name) => ({ name, run }))
  four[2].run = async () => {
    stopped = true
    return { passed: true }
  }
  const results = await runParts(four, { most: 2, stopped: () => stopped })
  assert.equal(highest, 2)
  assert.deepEqual(results.get('d'), { passed: false, waited: 'an interrupt' })
})

test('a part that waits for none before it, and a name given twice, are refused', async () => {
  await assert.rejects(runParts(parts(['a < b', 'b']), { most: 1 }), /"a" waits for "b"/)
  await assert.rejects(runParts(parts(['a', 'a']), { most: 1 }), /two parts are named "a"/)
})

test('a run takes what is wanted and what that waits for, but nothing done before', () => {
  const all = parts(['packages', 'build < packages', 'tests < build', 'lints < packages'])
  all[0].prepares = true
  const names = (wanted, done) =>
    taken(all, {
      wanted: (name) => wanted.includes(name),
      done: (name) => done.includes(name),
    }).map(({ name, after }) => [name, ...after].join(' < '))
  const everything = ['packages', 'build', 'tests', 'lints']
  assert.deepEqual(names(everything, []), [
    'packages',
    'build < packages',
    'tests < build',
    'lints < packages',
  ])
  assert.deepEqual(names(['tests'], []), ['packages', 'build < packages', 'tests < build'])
  assert.deepEqual(names(everything, ['build', 'lints']), ['tests'], 'nothing needs the packages')
  assert.deepEqual(names(everything, everything), [])
})
