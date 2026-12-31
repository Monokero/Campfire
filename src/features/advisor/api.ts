import { invoke } from '@tauri-apps/api/core'
import { compare, describe, type Card } from '../perception/equipment'

export type Material = { kind: 'rows' | 'crop'; ticket: string; until: number }
export type Field = 'style' | 'skill' | 'ascendancy' | 'weapon' | 'goal' | 'budget'
export type Facts = Record<Field, string>
export type Count = { paid: number; empty: number; failed: number; unknown: number }
export type Usage = { today: Count; week: Count; total: Count; warning: boolean }
export type Source = {
  id: string; domain: string; url: string; date: string; title: string; excerpt: string; region: string; patch: string
}
export type State = {
  enabled: boolean
  stable: boolean
  working: boolean
  usage: Usage
  saved: Facts
  facts: Facts
  ticket?: string
  draft?: string
  image?: string
  error?: string
  notice?: string
  plan?: { id: string; text: string; search: boolean; image: boolean; until: number; scope_label: string }
  material?: { id:string; label: string; until: number; image: boolean }
  turns: { id:string; question: string; answer: string; evidence: string; until: number; partial: boolean }[]
  sources: Source[]
  searched: string
  query: string
}
export type Op =
  | { type: 'build_draft'; ticket: string }
  | { type: 'status' | 'clear' | 'close' | 'cancel' | 'forget_material' }
  | { type: 'stage_crop'; until: number }
  | { type: 'stage_rows'; until: number; rows: string }
  | { type: 'preference'; field: Field; value: string; persist: boolean }
  | { type: 'preview'; ticket: string }
  | { type: 'search'; query: string }
  | { type: 'analyze'; question: string; price: string; context: boolean; material?: string; turns: string[]; sources: string[] }
  | { type: 'confirm' | 'open_source'; id: string }

export async function request(scope: string, op: Op, image?: string) {
  return invoke<State>('advisor_request', {scope, op, ...(image ? {image} : {})})
}

// A click here only transfers a bounded, already selected local copy. No key,
// network permission or screen-reading API is accessible to these helpers.
export async function stageAdvisorRows(scope: string, worn: Card | undefined, candidate: Card | undefined, selected: string[]): Promise<Material> {
  const until = Math.min(worn?.until ?? Infinity, candidate?.until ?? Infinity)
  const items = compare(worn, candidate)
  if (!Number.isFinite(until) || Date.now() >= until || !selected.length || selected.length>3 ||
    !selected.every(s=>items.some(item=>item.line===s))) throw Error('请重新勾选需要比较的属性。')
  const rows = describe(worn,candidate,selected)
  const result = await request(scope,{type:'stage_rows',until,rows})
  if (!result.ticket || Date.now()>=until) throw Error(result.error || '装备已过期，请重新选择。')
  return {kind:'rows',ticket:result.ticket,until}
}
export async function stageAdvisorCrop(scope: string, data: ImageData, until: number): Promise<Material> {
  if (Date.now()>=until || data.width*data.height>1440000) throw Error('选区过大或已过期。')
  const canvas = document.createElement('canvas')
  canvas.width = data.width
  canvas.height = data.height
  const out = canvas.getContext('2d',{alpha:false})
  if (!out) throw Error('无法生成选区。')
  out.putImageData(data,0,0)
  const image=canvas.toDataURL('image/png').split(',')[1]
  canvas.width=canvas.height=0
  if (!image || image.length>3145728) throw Error('图片太大，请缩小选区。')
  const result = await request(scope,{type:'stage_crop',until},image)
  if (!result.ticket || Date.now()>=until) throw Error(result.error || '选区已过期，请重新框选。')
  return {kind:'crop',ticket:result.ticket,until}
}

// This is only a hint. Rust classifies the original input as a command first.
export function searchIntent(q:string) {
  const search=/联网(?:检索|搜索|搜|查|看|找)|(?:网上|上网|全网|攻略站|攻略网站|百度|必应|论坛).{0,16}(?:搜|查|看|爬|找|检索|攻略|搜索)|(?:搜搜|搜一下|搜一搜|搜索|爬一下|爬取|检索|查一下).{0,24}(?:资料|攻略|网站|最新|流派|版本|论坛|网页)|(?:去|找|看看|搜|爬).{0,8}攻略(?:网)?站/.test(q)
  if ((search||/联网|上网/.test(q))&&/(?:不要|不用|不必|不想|不许|无需|不需要|禁止|请勿|取消|先不|别).{0,12}(?:联网|上网|论坛|网页|网站|检索|查|搜|爬)/.test(q))return 'declined'
  return search ? 'preview' : undefined
}
export function keywords(q:string) {
  const parts=q.split(/[？?！!。\n]/).map(x=>x.trim()).filter(Boolean)
  const first=parts[0] ?? q
  const chosen=parts.length>1 && /(?:网站|攻略|爬|联网|搜索|搜一下)/.test(parts.slice(1).join('')) ? first : q
  return chosen.replace(/^(?:麻烦|你能|请|帮我|能不能|可以|去|在|网上|联网|上网|查一下|搜一下|爬一下|搜搜|搜索|查查|检索|看看)+/,'')
    .replace(/[,，。？?！!]+$/,'').trim()
}
