import baseDefault, { named as alias } from './dep'
export interface Widget extends Base {
  readonly id: string
  count?: number
  run(input: string): Promise<void>
}
export type Mode = 'ready' | 'failed'
export type Indexed = typeof FLAGS[number]
export enum State { Ready = 'ready', Failed = 'failed' }
export const FLAGS = ['ready'] as const
export const answer: number = 42
export const arrow = async (items: string[]): Promise<number> => items.length
export function declared(input: string | null): string | undefined { return input ?? undefined }
export class WidgetImpl implements Widget {
  readonly id: string
  constructor(id: string) { this.id = id }
  async run(input: string): Promise<void> {}
}
export { declared as renamedDeclared }
export * from './reexport'
export default function defaultTarget(value: number): number { return value }
