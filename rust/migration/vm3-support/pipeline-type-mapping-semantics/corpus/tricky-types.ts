// Corpus fixture for ts2rust type-mapping audit.
// Each alias/interface is annotated with the expected Rust migration need.

// CASE 01 branded type: nominal typing must become a newtype struct with validation.
export type SessionId = string & { readonly __brand: 'SessionId' }

// CASE 02 multi-type union: needs a tagged enum, not concatenated identifier.
export type ConfigValue = string | number | boolean

// CASE 03 string-literal union with hyphenated and colliding members.
export type Status = 'in-progress' | 'done' | 'in_progress'

// CASE 04 numeric literal union.
export type ExitCode = 0 | 1 | 2

// CASE 05 boolean literal union.
export type Toggle = true | false

// CASE 06 single literal type (precision should be preserved or documented).
export type VersionTag = 'v1'

// CASE 07 mixed literal/type union with null.
export type MaybePort = number | null

// CASE 08 intersection of object types.
export interface Base { id: string }
export type WithMeta = Base & { meta: string }

// CASE 09 tuple types, including readonly tuple and labeled tuple.
export type Pair = [string, number]
export type ReadonlyPair = readonly [string, number]
export type LabeledTuple = [name: string, count: number, rest?: boolean]

// CASE 10 arrays: T[], Array<T>, readonly arrays, nested arrays, union arrays.
export type Names = string[]
export type Scores = Array<number>
export type FrozenNames = readonly string[]
export type Matrix = number[][]
export type Mixed = (string | number)[]

// CASE 11 Record/Map/Set including non-string keys and nested generic commas.
export type StringRecord = Record<string, number>
export type NumericRecord = Record<number, string>
export type GenericRecord<K extends string, V> = Record<K, V>
export type NestedMap = Map<string, Map<number, string>>
export type SimpleSet = Set<string>

// CASE 12 Promise unwrapping: async fn vs promise-returning non-async fn.
export type AsyncResult = Promise<string>
export type AsyncVoid = Promise<void>

// CASE 13 function types: callbacks, optional args, rest, void returns.
export type Callback = (error: Error | null, value?: string) => void
export type Variadic = (...args: string[]) => number

// CASE 14 generics with defaults and constraints.
export interface Box<T = string> { value: T }
export type Keys<T extends object> = keyof T
export interface Repo<T extends { id: string }> { get(id: string): T | undefined }

// CASE 15 indexed access types.
export type NameOf<T> = T extends { name: infer N } ? N : never
export type BaseId = Base['id']

// CASE 16 mapped type.
export type ReadonlyPartial<T> = { readonly [K in keyof T]?: T[K] }

// CASE 17 conditional type.
export type Flatten<T> = T extends Array<infer U> ? U : T

// CASE 18 template literal type.
export type EventName = `on${string}` | 'click'

// CASE 19 optional/null/undefined distinctions that matter for serde.
export interface Nullability {
  a?: string
  b: string | undefined
  c: string | null
  d: string | null | undefined
  e: undefined
}

// CASE 20 enum-like discriminated union (the critical pattern for events).
export type SessionEvent =
  | { type: 'started'; at: number }
  | { type: 'ended'; reason: string }

// CASE 21 numeric and string enums.
export enum Direction { Up, Down, Left, Right }
export enum Color { Red = 'red', Green = 'green' }

// CASE 22 Rust keyword collisions in member/type names.
export interface KeywordCollision {
  type: string
  match: boolean
  loop: number
  ref: string
}

// CASE 23 utility types commonly used in the harness.
export type PartialBase = Partial<Base>
export type Picked = Pick<Base, 'id'>
export type Omitted = Omit<Nullability, 'a'>
export type Nullable<T> = T | null

// CASE 24 built-in runtime types with no Rust primitive equivalent.
export interface RuntimeTypes {
  date: Date
  regex: RegExp
  error: Error
  bytes: Uint8Array
  buffer: ArrayBuffer
  bigintValue: bigint
  symbolValue: symbol
}

// CASE 25 recursive type.
export type JsonTree = string | number | boolean | null | JsonTree[] | { [key: string]: JsonTree }

// CASE 26 interface methods and index signatures (skeleton silently drops them).
export interface Methodical {
  readonly version: number
  dispose(): void
  get(key: string): string | undefined
  [key: string]: unknown
}
