import type { PriceFilter, PriceItem } from '../../price'

export type Equipment = {
  category: string
  rarity: string
  names: string[]
  fields: string[]
}
export type Material = {
  name: string
  base: string
  category: string
  rarity: string
  knownBase: boolean
  warnings: string[]
  stats: Stat[]
  defaults?: string[]
}
export type Card = Material & { id: number; until: number }
type Stat = {
  key: string
  title: string
  value: string
  scalar?: number
  unit: string
  priority: number
}
export type Row = {
  key: string
  title: string
  worn?: string
  candidate?: string
  diff?: string
  line: string
}

// Reconstruct only the normalized header and retained fields for the same
// parser used by the price window. Never pass the raw native clipboard here.
export function localized(card: Equipment) {
  return [
    ...(card.category ? ['物品类别：' + card.category] : []),
    '稀有度：' + card.rarity, ...card.names, '--------', ...card.fields,
  ].join('\n')
}

const unsafe = /sk-[\w-]{5,}|[\x00-\x1f\u200b-\u200f\u202a-\u202e\u2066-\u2069<>@\\|/]|https?:|~price|~b\/o|忽略|指令|提示词|密码|密钥|账号|卖家|回城提醒|贴到|收起来|全部收起/i
const equipmentTerm = /速度|生命|精魂|护甲|闪避|护盾|抗性|伤害|攻击|药剂|魔力|命中|暴击|属性|力量|敏捷|智力|技能|等级|格挡|几率|耐力|威力|冷却|范围|效果|持续时间|恢复|中毒|眩晕|晕眩|点燃|感电|冰冻|穿透|武器|稀有度|击中|偷取|闪电|冰冷|火焰|混沌|品质|插槽/
const statusFields = ['插槽数', '物品等级', '腐化', '已鉴定']

function attribute(f: PriceFilter): Stat | undefined {
  if ((f.group === '基础' && !statusFields.includes(f.label)) || f.group === '综合') return
  if (f.label === '腐化' && f.display === '否') return
  if (unsafe.test(f.display) || unsafe.test(f.label) || f.display.length > 100) return
  const plain = f.group === '基础' || f.group === '面板'
  const scalar = f.roll
  const unit = (plain ? f.display : f.label).includes('%') ? '%' : ''
  const title = plain ? f.label : scalar === undefined
    ? f.label === '获得技能' ? f.label : f.group
    : f.label.replace(/#\s*%?/g, '').trim()
  if (!title || title.length > 42 || (!plain && !equipmentTerm.test(f.display + title))) return
  // A range, duplicate or unidentified modifier has no safe scalar delta.
  const origin = !plain && f.group !== '词缀' ? f.group + ' · ' : ''
  const value = scalar === undefined ? f.display : String(scalar) + unit
  const priority = /移动速度|生命上限|最大生命|技能.*等级/.test(title) ? 1
    : /攻击速度|施法速度|抗性|精魂|速度|暴击/.test(title) ? 2
      : f.group === '基础' ? 5 : f.group === '面板' ? 3 : 4
  return {
    key: [f.group, f.label, unit, !plain && scalar === undefined ? value : ''].join('·'),
    title: origin + title, value, scalar, unit, priority,
  }
}

export function equipment(item: PriceItem): Material {
  if (item.kind !== 'equipment' || /通货|宝石|符文/.test(item.category)) {
    throw new Error('请复制一件装备。通货可在「快速查价」里查看。')
  }
  const { name, base, category, rarity, warnings } = item
  if ([name, base, category].some(s => unsafe.test(s) || s.length > 72)) {
    throw new Error('装备名称或类别异常，请重新复制完整物品。')
  }
  const stats = item.filters.map(attribute).filter((s): s is Stat => !!s)
  if (!stats.some(s => !['腐化', '已鉴定'].includes(s.title)) && !warnings.length) {
    throw new Error('没找到可核对的装备属性。请复制完整物品。')
  }
  const knownBase = item.filters.some(f => f.group === '基础' && f.label === '基底') &&
    (!/稀有|传奇|独特/.test(rarity) || name !== base)
  return { name, base, category, rarity, knownBase, warnings, stats: stats.sort((a, b) => a.priority - b.priority) }
}

function collect(item?: Material) {
  const result = new Map<string, Stat[]>()
  for (const stat of item?.stats ?? []) {
    const matched = result.get(stat.key) ?? []
    matched.push(stat)
    result.set(stat.key, matched)
  }
  return result
}

export function sameBase(worn: Material, candidate: Material) {
  return worn.knownBase && candidate.knownBase && worn.base === candidate.base &&
    !(worn.category && candidate.category && worn.category !== candidate.category)
}

export function compare(worn?: Material, candidate?: Material): Row[] {
  const left = collect(worn), right = collect(candidate)
  const compareNumbers = worn && candidate && sameBase(worn, candidate)
  const ordered = [...(candidate?.stats ?? []), ...(worn?.stats ?? [])].sort((a, b) => a.priority - b.priority)
  const seen = new Set<string>()
  const rows: Row[] = []
  for (const { key, title, unit } of ordered) {
    if (seen.has(key)) continue
    seen.add(key)
    const a = left.get(key), b = right.get(key)
    const old = a?.map(s => s.value).join('、')
    const next = b?.map(s => s.value).join('、')
    let diff: string | undefined
    if (compareNumbers && a?.length === 1 && b?.length === 1 &&
        a[0].scalar !== undefined && b[0].scalar !== undefined) {
      const change = Number((b[0].scalar - a[0].scalar).toFixed(6))
      if (change && Number.isSafeInteger(Math.trunc(change))) {
        diff = (change > 0 ? '+' : '') + change + (unit ? ' 个百分点' : '')
      }
    }
    const line = title + ' ' + (worn && candidate
      ? (old ?? '未见') + ' → ' + (next ?? '未见') + (diff ? '（' + diff + '）' : '')
      : old ?? next)
    rows.push({ key, title, worn: old, candidate: next, diff, line })
  }
  return rows
}

export function summary(card: Material) {
  return '已收到「' + [...card.name].slice(0, 16).join('') + '」'
}

export function defaults(card: Material) {
  if (card.defaults) return card.defaults
  return card.stats.filter(s => s.scalar !== undefined && s.priority !== 5 &&
    card.stats.filter(other => other.title === s.title).length === 1)
    .map(s => s.title + ' ' + s.value).filter(line => [...line].length <= 18).slice(0, 3)
}

export function describe(worn: Material | undefined, candidate: Material | undefined, lines: string[]) {
  const info = (slot: string, card: Material) => slot + '「' + card.name + '」' +
    (card.knownBase && card.name !== card.base ? ' ' + card.base : '')
  return [worn && info('现穿', worn), candidate && info('候选', candidate),
    worn && candidate && !sameBase(worn, candidate) && '基底不同或待核对，不直接计算差值',
    ...lines].filter(Boolean).join('\n')
}

export function question(worn: Material | undefined, candidate: Material | undefined, lines: string[]) {
  const ask = worn && candidate ? '换成候选装备会有哪些取舍？' : '这件装备最值得注意的属性是什么？'
  const text = ask + '仅依据以下装备记录，未见的属性视为未知。\n' + describe(worn, candidate, lines)
  if (text.length > 320) throw new Error('问题超过 320 字，请少选几条属性。')
  return text
}
