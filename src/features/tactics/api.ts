import { invoke } from '@tauri-apps/api/core'
import atlas from '../../../data/poe2-cn.json'

export const chapters = atlas.chapters.map(({ act, label }) => ({
  label,
  maps: atlas.maps.filter(m => m.kind === '赛季' && m.act === act).map(m => m.name),
})).filter(c => c.maps.length)

export const names = {
  archer: '密教射手', ape: '四臂猿', butcher: '法里顿屠夫', shaman: '阿扎卡萨满',
  shield: '抗远程兵', melee: '其他近战', ranged: '其他远程', other: '其他兵种',
} as const
export const options = {
  ezomyte: '艾兹麦士兵', faridun: '法里顿重装步兵', lost: '失落之民蛮兵', gemling: '古灵盾卫',
  unavailable: '没兵或资源不够',
} as const
export const tags = {
  beasts: '野兽', humans: '人类', ranged: '远程', other: '其他', block: '格挡兵紧邻敌猿',
} as const

export type Enemy = keyof typeof names
export type Squad = { kind: Enemy; count: number | null }
export type Formation = {
  rows: (Squad | null)[]
  allies: Record<keyof typeof tags, boolean>
  reserve: keyof typeof options | null
}

export type Status = {
  scene: number
  revision: number
  context: 'manual' | 'loading' | 'town' | 'field' | 'other'
  detected: string
  map: string
  formation: Formation
  hints: boolean
  hotkey: boolean
  armed: boolean
  combat: boolean
  expired: boolean
  remaining: number | null
  advice: string
  pin: null | 'waiting' | 'visible' | 'hidden' | 'crowded' | 'failed'
}

export type Op =
  | { type: 'status' | 'confirm' | 'edit' | 'dismiss' | 'finish' }
  | { type: 'hints' | 'hotkey'; enabled: boolean }
  | { type: 'select'; map: string }
  | { type: 'preview'; formation: Formation }

export const request = (scope: string, op: Op, revision?: number) =>
  invoke<Status>('tactics_request', { scope, op: op.type === 'status' ? op : { ...op, revision } })

// 1.0 · PoE2DB 简中战役表。重点仅用于提示核对，不建立敌方阵列。
export const candidates: Record<string, Enemy | undefined> = {
  强盗车队: 'butcher', 旱地水库: 'butcher', 阿扎卡村庄: 'shaman', 危机营地: 'shaman',
  不祥村庄: 'archer', 凶险仪祭场: 'archer', 失落之民仪祭场: 'shield', 驻防庄园: 'shield',
}

export function spot(index: number) {
  return (index < 4 ? '后排' : '前排') + '第' + (index % 4 + 1) + '列'
}

export const source = (mission: boolean) => invoke('reference', {
  page: mission ? 'Conquerors_of_Wraeclast_league' : 'Conquerors_of_Wraeclast',
})
