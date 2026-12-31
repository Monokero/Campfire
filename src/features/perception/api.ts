import { invoke } from '@tauri-apps/api/core'
import { parseItem } from '../../price'
import { equipment, type Equipment, type Material } from './equipment'

export type Signal = { id: number; source: 'item' | 'rejected' | 'snip' | 'unavailable' }
export type Status = {
  available: boolean
  shortcut: boolean
  quick: boolean
  signal?: Signal | null
  lease?: number
  remainingMs: number
  receipts?: { id: number; item: Equipment; remainingMs: number; defaults: string[] }[]
  hint?: string
  error?: string
}
type Command =
  | { type: 'status' | 'look' | 'read_item' | 'clear' | 'forget' }
  | { type: 'claim' | 'discard'; id: number }
  | { type: 'manual'; summary: string; rows: string[] }
  | { type: 'quick' | 'shortcut'; enabled: boolean }
  | { type: 'select'; leases: number[]; rows: string[] }

export const lifetime = 120_000
export const unavailable = '暂时不能连接感知服务，请确认工作台与后台版本一致。'
export const noItem = '没有确认新的装备。请重新复制并按 Alt+Q，或在这里直接粘贴。'
export const snipTip = '框选后回到这里，按 Ctrl+V 粘贴。按 Esc 取消框选。'
export const snipFallback = '如未打开系统截图，请按 Win+Shift+S 框选，再回来粘贴。'
export function errorText(e: unknown) {
  const text = e instanceof Error ? e.message : e
  return typeof text === 'string' && /^[\p{Script=Han}]/u.test(text) ? text.slice(0, 90) : unavailable
}
export async function request(scope: string, op: Command) {
  const result = await invoke<Status>('perception_request', { scope, op })
  if (result.error) throw new Error(result.error)
  return result
}

export type Payload =
  | { kind: 'image'; file: File }
  | { kind: 'item'; material: Material }
  | { kind: 'error'; message: string }

// The user's paste event is the *only* image/clipboard input on the web side.
// No navigator.clipboard, HTML, URL or general file-system access.
export function pastePayload(data: DataTransfer, inPanel: boolean): Payload | null {
  if (data.files.length) {
    if (data.files.length !== 1) return { kind: 'error', message: '请每次只选择一张图片。' }
    return { kind: 'image', file: data.files[0] }
  }
  const text = data.getData('text/plain')
  if (!inPanel && !/^\s*(?:物品(?:种类|类别|分类|类型)|稀\s*有\s*度|Item Class|Rarity)\s*[:：]/i.test(text)) return null
  if (/sk-[\w-]{5,}/i.test(text)) return { kind: 'error', message: '含疑似密钥，已丢弃这次粘贴。' }
  try {
    return { kind: 'item', material: equipment(parseItem(text)) }
  } catch (e) {
    return { kind: 'error', message: errorText(e) }
  }
}
