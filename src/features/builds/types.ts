import { invoke } from '@tauri-apps/api/core'

export type PanelProps = {
  scope: string
  close: () => void
  onDraft?: (text: string) => void
  draftBusy?: boolean
  onAdvisor?: (ticket: string) => Promise<void>
  material?: { kind: 'rows' | 'crop'; ticket: string; until: number }
}

export type Stage = {
  phase: string
  level: number | null
  node: string
  condition: string
  attributes: string[]
  upgrade: string
}
export type Plan = {
  id: string | null
  title: string
  skill: string
  link: string
  notes: string
  budget: string
  stages: Stage[]
  done: number
}
export const stage = (): Stage => ({ phase: '', level: null, node: '', condition: '', attributes: [], upgrade: '' })
export const plan = (): Plan => ({
  id: null, title: '', skill: '', link: '', notes: '', budget: '', stages: [stage()], done: 0,
})

export type Source = 'target' | 'current'
export const sourceName: Record<Source, string> = { target: '想抄的', current: '正在用的' }
export const slots: Record<string, string> = {
  'Ring 1': '戒指 1', 'Ring 2': '戒指 2', Boots: '鞋子', Helmet: '头盔', 'Body Armour': '胸甲',
  Gloves: '手套', Amulet: '项链', Belt: '腰带', 'Weapon 1': '主手', 'Weapon 2': '副手',
}
const cn: ReadonlyMap<string, string> = new Map([
  ['Infernal Step', '地狱阔步（火闪打）'], ['Duelist', '决斗者'], ['Master at Arms', '武器大师'],
  ['Twilight Longsword', '暮光长剑'], ["Oro's Sacrifice", '欧罗的贡品'],
  ['Ruby Ring', '红玉戒指'], ['Sapphire Ring', '蓝玉戒指'], ['Topaz Ring', '黄玉戒指'],
  ['Amethyst Ring', '紫晶戒指'], ['Iron Ring', '锻铁戒指'], ['Lazuli Ring', '青金戒指'],
  ['Rough Greaves', '粗制胫甲'], ['Iron Greaves', '铁锻胫甲'], ['Bronze Greaves', '青铜胫甲'], ['Stone Greaves', '坚石胫甲'],
])
export const display = (raw: string) => cn.get(raw) || raw
export type Snapshot = {
  level: number
  class: string
  ascendancy: string
  skill: string
  tree: string
  passives: number
  slots: { slot: string; name: string; base: string; replaceable: boolean }[]
  restriction: string | null
  remembered: boolean
  left: number | null
}
type Metric = 'life' | 'availableLife' | 'energyShield' | 'armour' | 'evasion' | 'movement' | 'block'
  | 'totalDps' | 'combinedDps' | 'effectiveLife' | 'physicalHit' | 'fireHit'
  | 'fireResist' | 'coldResist' | 'lightningResist' | 'chaosResist'
  | 'selfHit' | 'regen' | 'leech' | 'speed' | 'strength' | 'dexterity' | 'intelligence'
  | 'reqStr' | 'reqDex' | 'reqInt'
export type Metrics = Record<Metric, number | null>
export type Report = {
  source: Source
  slot: string | null
  from: string | null
  to: string | null
  before: Metrics
  after: Metrics | null
  conditions: {
    version: string
    tree: string
    class: string
    ascendancy: string
    level: number
    skill: string
    skillId: string
    skillLevel: number | null
    boss: string
    monsterLevel: number
    weaponSet: number
    weapon1: string
    weapon2: string
    dual: boolean
    oroLimited: boolean
    flames: number | null
  }
  warnings: string[]
  elapsedMs: number
  peakBytes: number | null
}
export type State = {
  ticket?: string
  verified: boolean
  storageError: boolean
  level: number | null
  manualLevel: number | null
  plans: Plan[]
  active: string | null
  next: string | null
  current: Snapshot | null
  target: Snapshot | null
  installed: boolean
  offlinePackage: boolean
  job: { id: string; task: 'install' | 'run'; phase: string; percent: number | null } | null
  report: Report | null
  problem: string | null
}

type Candidate = { type: 'paste'; slot: string; item: string } | { type: 'other'; slot: string }
export type Operation =
  | { type: 'question'; kind: 'route' | 'report' }
  | { type: 'status' | 'next' | 'purge' | 'uninstall' }
  | { type: 'import'; source: Source; text: string; remember: boolean }
  | { type: 'discard'; source: Source }
  | { type: 'level'; level: number | null }
  | { type: 'save'; plan: Plan }
  | { type: 'progress'; id: string; done: number }
  | { type: 'select'; id: string | null }
  | { type: 'delete' | 'cancel'; id: string }
  | { type: 'install'; version: string; offline: boolean }
  | { type: 'run'; source: Source; candidate: Candidate | null }
export const request = (scope: string, op: Operation) => invoke<State>('builds_request', { scope, op })
export type Act = (op: Operation, success?: (state: State) => void) => void
export type View = 'home' | 'edit' | 'routes' | 'import' | 'compare' | 'manage' | 'report'
export type Tools = {
  state: State
  go: (view: View) => void
  act: Act
  confirm: (question: string, note: string, submit: () => void) => void
}
