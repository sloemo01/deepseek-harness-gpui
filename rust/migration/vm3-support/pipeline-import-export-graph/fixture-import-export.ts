import './side-effect.ts'
import defaultB from './b.ts'
import * as namespaceC from './c.ts'
import { x, y as localY } from './d.ts'
import type { TypeE } from './e.ts'
import { type TypeF, valueF } from './f.ts'
import defaultG, * as namespaceG from './g.ts'
import { brand } from '@deepseek-ai/dsh-brand'

export const localValue = 1
export type LocalType = 'a' | 'b'
export default function fallback(): number { return localValue }
export { localValue as renamedValue, type LocalType }
export * from './b.ts'
export * as namespaceReexport from './c.ts'
export { x as reexportedX } from './d.ts'
