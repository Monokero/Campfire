import { invoke } from '@tauri-apps/api/core'

export type Side = 'left' | 'right'
export type PinPayload = { text: string } | { image: string }
export type PinStyle = {
  side: Side
  automatic?: true
  x?: number
  y: number
  scale: number
  opacity: number
  desktop: boolean
  minutes: number
}
export type PinItem = {
  id: number
  style: PinStyle
  text: string | null
  remaining: number | null
  visibility: 'waiting' | 'visible' | 'hidden' | 'crowded' | 'failed'
  shortened: boolean
}
export type PinState = { items: PinItem[] }
export type PinCommand =
  | { type: 'list' }
  | { type: 'show'; payload: PinPayload; style: PinStyle }
  | { type: 'close'; target: 'all' | 'last' }
  | { type: 'toggle'; id: number; hidden: boolean }
  | { type: 'edit'; id: number; style: PinStyle }
  | { type: 'delete'; id: number }

export const defaults: PinStyle = {
  side: 'right', automatic: true, y: 40, scale: 100, opacity: 84, desktop: false, minutes: 15,
}

export const looksLikeKey = (value: string) => /sk-[a-z0-9_-]{8,}/i.test(value)
export async function pinRequest(scope: string, op: PinCommand) {
  if (op.type === 'show' && 'text' in op.payload) {
    const text = op.payload.text.trim()
    if (looksLikeKey(text)) throw '含疑似密钥，已停止贴屏。'
    if (!text || text.length > 2400 || [...text].length > 1200) throw '请选取 1–1200 字贴到屏幕上。'
  }
  return invoke<PinState>('pins_request', { scope, op })
}

export function showPin(payload: PinPayload, side: Side = 'right', scope: string, y?: number) {
  const style = y == null ? { ...defaults, side } : { ...defaults, side, automatic: undefined, y }
  return pinRequest(scope, { type: 'show', payload, style })
}

export function closePins(target: 'last' | 'all', scope: string) {
  return pinRequest(scope, { type: 'close', target })
}

// Transfer pixels only on explicit submission. The daemon returns a short-lived,
// single-use handle bound to this scope. Never send a URL or a local file name.
export function stageImage(scope: string, image: ImageData) {
  return invoke<string>('pins_upload', new Uint8Array(image.data.buffer, image.data.byteOffset, image.data.byteLength), {
    headers: {
      'x-pin-scope': scope,
      'x-pin-width': String(image.width),
      'x-pin-height': String(image.height),
    },
  })
}

export async function preview(scope: string, id: number) {
  const raw = await invoke<ArrayBuffer>('pins_preview', { scope, id })
  const dimensions = new DataView(raw)
  const width = dimensions.getUint32(0, true)
  const height = dimensions.getUint32(4, true)
  if (width < 1 || height < 1 || width > 320 || height > 320 || raw.byteLength !== 8 + width * height * 4) {
    throw new Error('预览已失效。')
  }
  return new ImageData(new Uint8ClampedArray(raw, 8), width, height)
}

export const sideText = (side: Side) => side === 'right' ? '右侧' : '左侧'
export const position = (style: PinStyle) => style.x == null ? sideText(style.side) : '自选位置'
export const confirmation = (style: PinStyle) =>
  '已贴到' + position(style) + (style.desktop ? '，桌面也可见' : '，回到游戏可见')

export const errorText = (e: unknown) => typeof e === 'string' && /^[\p{Script=Han}]/u.test(e)
  ? e.slice(0, 68)
  : '贴屏暂不可用，请确认工作台与后台版本一致。'
