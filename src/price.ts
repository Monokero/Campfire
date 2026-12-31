// No network or persistence. The entire public currency board is matched locally.
export type Unit = 'e' | 'd' | 'c'
export const unitName: Record<Unit, string> = { e: '崇高石', d: '神圣石', c: '混沌石' }
export type PriceFilter = {
  id: string
  group: '基础' | '面板' | '词缀' | '综合' | '符文' | '自带'
  label: string
  display: string
  selected: boolean
  min: number | null
  max: number | null
  numeric: boolean
  /** The exact scalar on the item. min may later be lowered for price search. */
  roll?: number
}
export type PriceItem = {
  kind: 'equipment' | 'currency'
  name: string
  base: string
  rarity: string
  category: string
  quantity: number
  filters: PriceFilter[]
  warnings: string[]
}
export type CurrencyRow = {
  name: string
  english: string
  unit: Unit
  buy: number | null
  sell: number | null
  at: string
  suspect: boolean
}
export type CurrencyBoard = { season: string; rows: CurrencyRow[]; cached: boolean }
export type CurrencyQuote = Pick<CurrencyRow, 'unit' | 'buy' | 'sell' | 'at'> & { warnings: string[] }

function validNumber(n: number) {
  return Number.isFinite(n) && Math.abs(n) <= Number.MAX_SAFE_INTEGER
}

export function formatConditions(item: PriceItem): string {
  const lines = item.filters.filter(f => f.selected).map(f => {
    const { min, max } = f
    if ((min !== null && !validNumber(min)) || (max !== null && !validNumber(max)) ||
        (min !== null && max !== null && min > max)) {
      throw new Error('请检查「' + f.label + '」的上下限。')
    }
    const limits = [min === null ? '' : '≥ ' + min, max === null ? '' : '≤ ' + max].filter(Boolean)
    const value = f.numeric ? limits.join(' 且 ') || '不限数值' : f.display
    return [f.label, value].filter(Boolean).join('：')
  })
  if (!lines.length) throw new Error('至少勾选一项比价条件。')
  return ['国服 PoE 2 市集对照 · 请核对同一赛季', ...lines].join('\n')
}

type Sample = { unit: Unit; count: number; min: number; max: number; median: number }

// Only whole price lines count. Never search prose, account names, dates or item stats for numbers.
const priceLine = /^(?:(?:标价|价格|售价|一口价|固定价格|精确价格|直购价|要价|price|buyout|asking price)\s*[:：]?\s*|(?:备注|note)\s*[:：]\s*)?(?:~(?:b\/o|price)\s+)?(\d{1,10}(?:\.\d{1,6})?)\s*(?:[x×]\s*)?(崇高石?|神圣石?|混沌石?|e|ex|exalted(?: orbs?)?|d|div|divine(?: orbs?)?|c|chaos(?: orbs?)?)$/i

export function summarizeListings(text: string): { ignored: number; groups: Sample[] } {
  const prices = new Map<Unit, number[]>()
  let ignored = 0
  for (const line of text.split(/\r\n?|\n/)) {
    const s = line.trim()
    if (!s) continue
    const m = s.length < 100 && s.normalize('NFKC').match(priceLine)
    if (!m || !(Number(m[1]) > 0)) {
      ignored++
      continue
    }
    const unit = /^[e崇]/i.test(m[2]) ? 'e' : /^[d神]/i.test(m[2]) ? 'd' : 'c'
    const group = prices.get(unit) ?? []
    group.push(Number(m[1]))
    prices.set(unit, group)
  }
  const groups = Array.from(prices, ([unit, list]) => {
    list.sort((a, b) => a - b)
    const count = list.length
    const mid = (count - 1) / 2
    const median = (list[Math.floor(mid)] + list[Math.ceil(mid)]) / 2
    return { unit, count, min: list[0], max: list[count - 1], median: Number(median.toFixed(7)) }
  })
  return { ignored, groups }
}

function timestamp(at: string) {
  if (!/^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d$/.test(at)) return NaN
  const date = Date.parse(at.replace(' ', 'T') + 'Z')
  if (!Number.isFinite(date) || new Date(date).toISOString().slice(0, 19).replace('T', ' ') !== at) return NaN
  return date - 8 * 3600000 // All board times are Beijing time, including on non-CN PCs.
}

function positive(n: number | null) {
  return n !== null && validNumber(n) && n > 0 ? n : null
}

export function currencyQuote(
  board: CurrencyBoard, name: string, quantity: number, target?: Unit, now = Date.now(),
): CurrencyQuote {
  const warnings = new Set<string>()
  const rates = new Map<string, CurrencyRow>()
  const empty = { buy: null, sell: null }
  let unit = target ?? 'e'
  let at = ''
  function unavailable(reason: string): CurrencyQuote {
    warnings.add(reason)
    return { unit, at, ...empty, warnings: Array.from(warnings) }
  }
  function market(item: string): CurrencyRow {
    const known = rates.get(item)
    if (known) return known
    const matches = board.rows.filter(r => r.name === item || (r.english && r.english.toLowerCase() === item.toLowerCase()))
    if (matches.length !== 1) {
      throw new Error(matches.length ? '同名通货有多个条目，无法确定对应价格。' : '当季没有「' + item + '」的可用行情。')
    }
    const row = matches[0]
    if (!target && item === name) unit = row.unit
    const age = (now - timestamp(row.at)) / 3600000
    if (!Number.isFinite(age) || age < 0) throw new Error('「' + row.name + '」采集时间缺失或异常。')
    if (at && at !== row.at) warnings.add('折算采用多个时点，显示最早采集时间。')
    if (!at || at > row.at) at = row.at
    if (age > 6) throw new Error('「' + row.name + '」行情已超过 6 小时，暂停报价。')
    if (age > 3) warnings.add('采集已超过 3 小时，请在游戏内核对。')
    const buy = positive(row.buy)
    const sell = positive(row.sell)
    if (row.suspect || (buy && sell && sell > buy)) throw new Error('「' + row.name + '」报价异常，已暂停使用。')
    if (!buy && !sell) throw new Error('「' + row.name + '」没有有效挂价。')
    const current = { ...row, buy, sell }
    rates.set(item, current)
    return current
  }

  // Cost to acquire, or proceeds from selling, one unit measured in Exalted Orbs.
  const one = { buy: 1, sell: 1 }
  function inExalted(u: Unit) {
    if (u === 'e') return one
    const row = market(unitName[u])
    if (row.unit !== 'e') throw new Error('没有可核对的崇高石汇率。')
    return row
  }
  if (!Number.isSafeInteger(quantity) || quantity <= 0 || quantity > 1_000_000) return unavailable('请填有效的正整数数量。')
  if (!name.trim() || !board.season) return unavailable('请选择当季通货。')
  try {
    const exalted = name === unitName.e || /^Exalted Orb$/i.test(name)
    if (exalted && !target) unit = 'd'
    const source = exalted ? { ...one, name: unitName.e, unit: 'e' as const } : market(name)
    if (source.name === unitName[unit]) return unavailable('计价单位与物品相同，请换一个单位。')
    const before = unit === source.unit ? one : inExalted(source.unit)
    const after = unit === source.unit ? one : inExalted(unit)
    // To pay the ask in a different currency, sell that currency at its bid.
    // To receive the proceeds in it, buy the currency at its ask.
    const buy = source.buy && before.buy && after.sell ? positive(quantity * source.buy * before.buy / after.sell) : null
    const sell = source.sell && before.sell && after.buy ? positive(quantity * source.sell * before.sell / after.buy) : null
    if (!buy || !sell) warnings.add('缺少有效挂价或换算汇率，空缺方向不估算。')
    return { unit, buy, sell, at, warnings: Array.from(warnings) }
  } catch (error) {
    return unavailable(error instanceof Error ? error.message : '暂时无法折算。')
  }
}

const invalidItem = '未识别国服物品，请悬停后复制完整物品，包含稀有度和物品名称。'
const separator = /^-{4,}$/
const currencyClass = /^(?:可堆叠通货|通货|货币|堆叠通货|符文|精华|催化剂|预兆|灵核|驱灵仪式|未切割的宝石|未切割的技能宝石)$/
const equipmentRarity = /^(?:普通|魔法|稀有|传奇|独特|普通物品|魔法物品|稀有物品|传奇物品)$/
const panel = /^(品质|护甲|护甲值|闪避|闪避值|能量护盾|精魂|格挡几率|格挡率|每秒攻击次数|暴击率|暴击几率|物理伤害|元素伤害|火焰伤害|冰霜伤害|冰冷伤害|闪电伤害|混沌伤害|攻击速度|药剂充能|武器范围|武器距离)\s*[:：]\s*(.+)$/
const skip = /^(?:需求|需要|要求|等级[ :：]|未鉴定|未辨识|已鉴定|已辨识|已腐化|被腐化|腐化$|已瓦解|未腐化|引路石掉落|物品掉落|每次使用|目前有|只能在|右键|点击|按住|按下|备注|注释|标价|售价|价格|卖家|帐号|账号|~|Note:|Item Level:|Corrupted$)/i
const numericRoll = /[+-]?\d+(?:\.\d+)?/g
const bracketRoll = /\s*[(（]\s*[+-]?\d+(?:\.\d+)?\s*[-~至]\s*[+-]?\d+(?:\.\d+)?\s*[)）]/g

/** Parse a single Ctrl+C or Ctrl+Alt+C item. Unknown prose never goes into a network query. */
export function parseItem(text: string): PriceItem {
  if (!text || text.length > 32_768) throw new Error(invalidItem)
  const lines = text.trim().split(/\r\n?|\n/).map(l => l.trim()).filter(Boolean)
  if (lines.length > 240 || lines.some(l => l.length > 360)) throw new Error(invalidItem)
  const end = lines.findIndex(l => separator.test(l))
  const header = lines.slice(0, end)
  const head = header[0]?.match(/^物品(?:类别|种类|类型|分类)\s*[:：]\s*(.{1,32})$/)
  const category = head?.[1] ?? ''
  const rarityLabel = /^稀\s*有\s*度\s*[:：]\s*(\S+)$/
  const rarity = header[head ? 1 : 0]?.match(rarityLabel)?.[1]
  const names = header.slice(head ? 2 : 1)
  if (end < 2 || !rarity || names.length < 1 || names.length > 2 ||
      names.some(n => n.length > 90 || /[:：{}<>@]|https?:|~price|~b\/o/i.test(n))) throw new Error(invalidItem)
  const body = lines.slice(end + 1)
  if (body.some(l => rarityLabel.test(l))) throw new Error('请一次只粘贴一件物品。')
  const name = names[0]
  const base = names[names.length - 1]
  const filters: PriceFilter[] = []
  const warnings: string[] = []
  const item = { name, base, rarity, category, filters, warnings }
  if (body.every(l => separator.test(l))) throw new Error(invalidItem)
  if (currencyClass.test(category) || currencyClass.test(rarity)) {
    if ((category && !currencyClass.test(category)) || names.length !== 1 ||
        (!currencyClass.test(rarity) && !/^(?:普通|普通物品)$/.test(rarity))) throw new Error(invalidItem)
    const stack = body.find(l => /^(堆叠数量|堆叠大小|堆叠数|数量)\s*[:：]/.test(l))
    const match = stack?.match(/[:：]\s*(\d+)\s*(?:[\/／]\s*(\d+))?$/)
    const quantity = match ? Number(match[1]) : 1
    if ((stack && !match) || !quantity || quantity > 1_000_000 || (match?.[2] && quantity > Number(match[2]))) {
      throw new Error('堆叠数量异常，请重新复制。')
    }
    if (!stack) warnings.push('未见堆叠数量，按 1 件计算。')
    return { kind: 'currency', ...item, quantity }
  }
  if (!equipmentRarity.test(rarity)) throw new Error(invalidItem)
  const legendary = /传奇|独特/.test(rarity)
  const magic = /魔法/.test(rarity)
  const unidentified = body.some(l => /^(未鉴定|未辨识)$/.test(l))
  const corrupted = body.some(l => /^(?:已|被)?腐化$/.test(l))
  function add(group: PriceFilter['group'], label: string, display: string, selected = false, value?: number) {
    if (filters.length >= 100) throw new Error('物品内容过长，请只复制一件物品。')
    const numeric = value !== undefined && validNumber(value)
    const min = numeric ? value : null
    const f = { id: 'f' + filters.length, group, label, display, selected, min, max: null, numeric,
      roll: numeric ? value : undefined }
    filters.push(f)
    return f
  }
  if (legendary && names.length > 1 && !unidentified) add('基础', '传奇名称', name, true)
  if (category) add('基础', '物品类别', category, magic && names.length === 1)
  if (!magic || names.length === 2 || unidentified) add('基础', '基底', base, !legendary || names.length === 1 || unidentified)
  else warnings.push('魔法物品名称可能带词缀，请手动核对基底。')
  add('基础', '稀有度', rarity, true)
  add('基础', '腐化', corrupted ? '是' : '否', true)
  if (unidentified) {
    add('基础', '已鉴定', '否', true)
    warnings.push('未鉴定，仅比对能看到的属性。')
  }
  const candidates: { filter: PriceFilter; priority: number }[] = []
  let tier = ''
  let group: PriceFilter['group'] = '词缀'
  let meta = false
  let resistSum = 0
  let resists = 0
  for (const line of body) {
    if (separator.test(line)) {
      tier = ''
      meta = false
      group = '词缀'
      continue
    }
    if (/^[{｛]/.test(line)) {
      meta = true
      const rank = line.match(/(?:等阶|阶级|阶层|位阶|Tier)\s*[:：]?\s*(\d+)/i)?.[1]
      tier = rank ? 'T' + rank + ' · ' : ''
      group = /符文|灵核/.test(line) ? '符文' : /基底|固定|固有|隐式/.test(line) ? '自带' : '词缀'
      continue
    }
    if (skip.test(line)) continue
    const level = line.match(/^物品等级\s*[:：]\s*(\d+)$/)
    if (level) {
      add('基础', '物品等级', level[1], false, Number(level[1]))
      continue
    }
    const sockets = line.match(/^(?:插槽|镶孔|孔数)\s*[:：]\s*(.+)$/)
    if (sockets) {
      const value = sockets[1]
      const count = /^\d+$/.test(value) ? Number(value) :
        /^[A-Za-z\s-]+$/.test(value) ? value.replace(/[\s-]/g, '').length : undefined
      add('基础', '插槽数', count === undefined ? value : String(count), false, count)
      continue
    }
    const stat = line.match(panel)
    if (stat) {
      const display = stat[2].replace(/\s*\((?:augmented|enhanced|fire|cold|lightning|chaos|已增强)\)/gi, '')
      const scalar = display.match(/^([+-]?\d+(?:\.\d+)?)\s*%?$/)
      add('面板', stat[1], display, false, scalar ? Number(scalar[1]) : undefined)
      continue
    }
    const skill = line.match(/^(?:获得技能|授予技能|提供技能)\s*[:：]\s*(.+)$/)
    if (skill) {
      add('自带', '获得技能', skill[1])
      continue
    }
    if (!meta && (!/\d/.test(line) || /[。！？“”]|^["'—]|[:：]/.test(line))) continue
    const kind = /[(（](?:rune|符文|灵核)[)）]/i.test(line) ? '符文' :
      /[(（](?:implicit|基底属性|固有)[)）]/i.test(line) ? '自带' : group
    const clean = line.replace(bracketRoll, '').replace(/\s*[(（](?:rune|符文|灵核|implicit|基底属性|固有|crafted)[)）]/gi, '').trim()
    if (!clean) continue
    const values = clean.match(numericRoll)
    const scalar = values?.length === 1 && !/数值不可调整/.test(clean) ? Number(values[0]) : undefined
    const label = scalar === undefined ? (kind === '词缀' ? '属性' : kind) :
      clean.replace(numericRoll, '#').replace(/\s+/g, ' ')
    const f = add(kind, label, tier + line, false, scalar)
    if (kind !== '词缀' || !f.numeric || scalar === undefined || scalar <= 0 || unidentified || legendary) continue
    // Sum only unambiguous, unconditional elemental resistance lines, never caps or conversion effects.
    const resist = clean.replace(/\s/g, '').match(/^(火焰|冰冷|冰霜|闪电|所有元素|全元素|元素)抗性\+?[\d.]+%$/)
    if (resist) {
      const weight = resist[1].includes('元素') ? 3 : 1
      resistSum += scalar * weight
      resists += weight
    }
    const priority = /技能.*等级|移动速度/.test(clean) ? 3 : /生命上限|最大生命|精魂|攻击速度|施法速度/.test(clean) ? 2 : 1
    candidates.push({ filter: f, priority })
  }
  if (!filters.some(f => f.group !== '基础' || ['物品等级', '插槽数', '已鉴定'].includes(f.label))) {
    throw new Error(invalidItem)
  }
  if (resists > 1) {
    const total = Number(resistSum.toFixed(2))
    const pseudo = add('综合', '显式元素抗性合计 #%', total + '%', false, total)
    // Do not default to both a total and its individual component.
    if (candidates.length > 1) candidates.push({ filter: pseudo, priority: 2 })
  }
  // Start with two useful comparisons and a modest tolerance. Do not force all rolls to match.
  let selected = 0
  const useTotal = candidates.some(c => c.filter.group === '综合')
  for (const { filter } of candidates.sort((a, b) => b.priority - a.priority)) {
    if (useTotal && filter.group === '词缀' && /抗性/.test(filter.label)) continue
    filter.selected = true
    const value = filter.min!
    if (value >= 10 && Number.isInteger(value)) filter.min = Math.floor(value * 0.9)
    if (++selected === 2) break
  }
  if (legendary && names.length === 1 && !unidentified) warnings.push('未见独立的传奇名称，请核对基底。')
  return { kind: 'equipment', ...item, quantity: 1 }
}
