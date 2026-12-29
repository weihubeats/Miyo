export type DiffKind = 'equal' | 'add' | 'del'

export interface DiffRow {
  kind: DiffKind
  text: string
  oldLine: number | null
  newLine: number | null
}

export interface DiffResult {
  rows: DiffRow[]
  added: number
  removed: number
}

const MAX_LCS_CELLS = 4_000_000

function splitLines(text: string): string[] {
  return text.replace(/\r\n/g, '\n').split('\n')
}

export function diffLines(before: string, after: string): DiffResult {
  const a = splitLines(before)
  const b = splitLines(after)
  let prefix = 0
  while (prefix < a.length && prefix < b.length && a[prefix] === b[prefix]) prefix += 1
  let suffix = 0
  while (
    suffix < a.length - prefix &&
    suffix < b.length - prefix &&
    a[a.length - 1 - suffix] === b[b.length - 1 - suffix]
  ) {
    suffix += 1
  }
  const midA = a.slice(prefix, a.length - suffix)
  const midB = b.slice(prefix, b.length - suffix)
  const rows: DiffRow[] = []
  for (let i = 0; i < prefix; i += 1) {
    rows.push({ kind: 'equal', text: a[i], oldLine: i + 1, newLine: i + 1 })
  }
  const aMidEnd = a.length - suffix
  const bMidEnd = b.length - suffix
  if (midA.length === 0) {
    for (let j = 0; j < midB.length; j += 1) {
      rows.push({
        kind: 'add',
        text: midB[j],
        oldLine: null,
        newLine: prefix + j + 1,
      })
    }
  } else if (midB.length === 0) {
    for (let i = 0; i < midA.length; i += 1) {
      rows.push({
        kind: 'del',
        text: midA[i],
        oldLine: prefix + i + 1,
        newLine: null,
      })
    }
  } else if (midA.length * midB.length > MAX_LCS_CELLS) {
    for (let i = 0; i < midA.length; i += 1) {
      rows.push({ kind: 'del', text: midA[i], oldLine: prefix + i + 1, newLine: null })
    }
    for (let j = 0; j < midB.length; j += 1) {
      rows.push({ kind: 'add', text: midB[j], oldLine: null, newLine: prefix + j + 1 })
    }
  } else {
    const n = midA.length
    const m = midB.length
    const width = m + 1
    const table = new Uint32Array((n + 1) * width)
    for (let i = n - 1; i >= 0; i -= 1) {
      for (let j = m - 1; j >= 0; j -= 1) {
        table[i * width + j] =
          midA[i] === midB[j]
            ? table[(i + 1) * width + j + 1] + 1
            : Math.max(table[(i + 1) * width + j], table[i * width + j + 1])
      }
    }
    let i = 0
    let j = 0
    while (i < n || j < m) {
      if (i < n && j < m && midA[i] === midB[j]) {
        rows.push({
          kind: 'equal',
          text: midA[i],
          oldLine: prefix + i + 1,
          newLine: prefix + j + 1,
        })
        i += 1
        j += 1
      } else if (j < m && (i === n || table[i * width + j + 1] > table[(i + 1) * width + j])) {
        rows.push({ kind: 'add', text: midB[j], oldLine: null, newLine: prefix + j + 1 })
        j += 1
      } else {
        rows.push({ kind: 'del', text: midA[i], oldLine: prefix + i + 1, newLine: null })
        i += 1
      }
    }
  }
  for (let k = 0; k < suffix; k += 1) {
    rows.push({
      kind: 'equal',
      text: a[aMidEnd + k],
      oldLine: aMidEnd + k + 1,
      newLine: bMidEnd + k + 1,
    })
  }
  let added = 0
  let removed = 0
  for (const row of rows) {
    if (row.kind === 'add') added += 1
    if (row.kind === 'del') removed += 1
  }
  return { rows, added, removed }
}
