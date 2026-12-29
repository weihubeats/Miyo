import test from 'node:test'
import assert from 'node:assert/strict'
import { diffLines } from './diff.ts'

test('diffLines reports no changes for identical source', () => {
  const result = diffLines('a\nb', 'a\nb')
  assert.equal(result.added, 0)
  assert.equal(result.removed, 0)
  assert.equal(result.rows.every((row) => row.kind === 'equal'), true)
})

test('diffLines marks additions and deletions with line numbers', () => {
  const result = diffLines('a\nb\nc', 'a\nB\nc\nd')
  assert.equal(result.added, 2)
  assert.equal(result.removed, 1)
  const del = result.rows.find((row) => row.kind === 'del')
  assert.equal(del?.text, 'b')
  assert.equal(del?.oldLine, 2)
  const adds = result.rows.filter((row) => row.kind === 'add')
  assert.deepEqual(
    adds.map((row) => row.text),
    ['B', 'd'],
  )
  assert.equal(adds[0].newLine, 2)
  assert.equal(adds[1].newLine, 4)
})

test('diffLines keeps trailing newline differences visible', () => {
  const result = diffLines('echo hi', 'echo hi\n')
  assert.equal(result.added, 1)
  assert.equal(result.removed, 0)
})

test('diffLines handles a complete replacement', () => {
  const result = diffLines('old', 'new')
  assert.equal(result.removed, 1)
  assert.equal(result.added, 1)
  assert.deepEqual(
    result.rows.map((row) => row.kind),
    ['del', 'add'],
  )
})
