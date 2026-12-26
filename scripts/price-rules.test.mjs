// node --test scripts/price-rules.test.mjs (Node 24). Synthetic, no game, login or network.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { currencyQuote, formatConditions, parseItem, summarizeListings } from '../src/price.ts'

const rare = [
  '物品类别: 护甲', '稀有度: 稀有', '测试 护甲', '合成背心', '--------',
  '品质: +14% (augmented)', '闪避值: 359 (augmented)', '--------',
  '需求： 等级 45, 70 敏捷', '--------', '插槽: S S', '--------', '物品等级: 75', '--------',
  '护甲、闪避和能量护盾提高 19% (rune)', '--------',
  '{ 亵渎的 前缀属性 "甲" (等阶：2) — 生命, 闪避 }',
  '闪避值提高 24 (22-28)%', '+54 (50-60) 生命上限',
  '{ 后缀属性 "乙" (等阶：3) — 元素, 火焰, 抗性 }', '火焰抗性 +32 (31-35)%',
  '{ 打造的 后缀属性 "丙" (等阶：3) — 元素, 闪电, 抗性 }', '闪电抗性 +33 (31-35)%',
  '--------', '引路石掉落', '备注: ~price 88 exalted',
].join('\r\n')

test('detailed CN item distinguishes rolled values, ranges, sockets, tiers, rune and requirements', () => {
  const item = parseItem(rare)
  const find = label => item.filters.find(f => f.label === label)
  assert.equal(item.kind, 'equipment')
  assert.equal(item.base, '合成背心')
  assert.equal(find('插槽数').min, 2)
  assert.equal(find('品质').min, 14)
  assert.equal(find('物品等级').min, 75)
  assert.equal(item.filters.find(f => f.group === '符文').min, 19)
  assert.equal(find('显式元素抗性合计 #%').display, '65%')
  const life = find('# 生命上限')
  assert.match(life.display, /^T2 .*54/)
  assert.equal(life.min, 48)
  assert.deepEqual(item.filters.filter(f => f.selected && f.numeric).map(f => f.label),
    ['# 生命上限', '显式元素抗性合计 #%'])
  assert.doesNotMatch(JSON.stringify(item), /需求|敏捷|引路石|~price|88 exalted/)
  assert.doesNotMatch(formatConditions(item), /测试 护甲|插槽|~price/)
  life.min = 50
  life.max = 60
  assert.match(formatConditions(item), /≥ 50 且 ≤ 60/)
  life.max = 30
  assert.throws(() => formatConditions(item), /上下限/)
  life.selected = false
  assert.doesNotMatch(formatConditions(item), /生命上限/)
  assert.throws(() => formatConditions({ ...item, filters: [] }))
})

test('legendary, implicit, display-only range and corrupted rolls outside printed bounds', () => {
  const item = parseItem([
    '物品类别: 战矛', '稀有度: 传奇', '测试传奇', '测试长矛', '--------',
    '闪电伤害: 1 或 91 (lightning)', '暴击率: 5.00%', '每秒攻击次数: 2.36 (augmented)', '--------',
    '获得技能: 测试投掷', '--------', '{ 基底属性 }', '攻击速度提高 7 (7-10)%', '--------',
    '{ 传奇属性 — 攻击, 速度 }', '攻击速度提高 34 (15-30)%', '附加 1 - 91 (80-120) 闪电伤害',
    '--------', '一段说明文字。', '--------', '被腐化',
  ].join('\n'))
  const f = item.filters
  assert.equal(f.find(v => v.group === '词缀' && v.numeric).min, 34)
  assert.equal(f.find(v => v.display.startsWith('附加')).numeric, false)
  assert.equal(f.find(v => v.display.startsWith('1 或')).numeric, false)
  assert.equal(f.find(v => v.label === '每秒攻击次数').min, 2.36)
  assert.equal(f.filter(v => v.group === '自带').length, 2)
  assert.match(formatConditions(item), /传奇名称：测试传奇/)
  assert.match(formatConditions(item), /腐化：是/)
  assert.doesNotMatch(formatConditions(item), /测试长矛|攻击速度|说明文字/)
})

test('unidentified unique and normal copy do not infer extra stats', () => {
  const unidentified = parseItem('物品类别: 箭袋\n稀有度: 传奇\n测试箭袋\n--------\n未鉴定')
  assert.match(formatConditions(unidentified), /基底：测试箭袋/)
  assert.doesNotMatch(formatConditions(unidentified), /传奇名称/)
  const item = parseItem('稀有度：稀有\n合成靴\n长靴\n--------\n移动速度提高 25%\n+36 最大生命\n+5% 火焰抗性上限')
  assert.ok(item.filters.some(f => f.display.includes('移动速度') && f.min === 22))
  assert.equal(item.filters.filter(f => f.group === '综合').length, 0)
})

const stack = '物品类别: 可堆叠通货\n稀 有 度: 通货\n神圣石\n--------\n堆叠数量: 3/10'
test('currency stack and invalid/contradictory or unrelated clipboard contents', () => {
  const result = parseItem(stack)
  assert.equal(result.kind, 'currency')
  assert.equal(result.quantity, 3)
  for (const text of ['', '无关文本', rare + '\n' + stack,
    '稀有度: 稀有\n无关人\n--------\n一般消息',
    '稀有度: 通货\n神圣石\n--------\n',
    stack.replace('度: 通货', '度: 随手写'), stack.replace('可堆叠通货', '战矛'),
    stack.replace('3/10', '11/10'), stack.replace('3/10', '0/10'), stack.replace('3/10', '3/10件')]) {
    assert.throws(() => parseItem(text))
  }
})

test('listing samples are grouped by currency, never taken from item stats, account names or prose', () => {
  const result = summarizeListings([
    '价格：10 崇高石', '12e', '备注: ~price 17 exalted', '１．５ 神圣石', '~b/o 2 divine', '3 × 混沌石',
    '天赋 77', '商家: 123e', '物品等级: 84', '2026-01-01', '我想花 10d', '0e', '-18d', '1e 3d', '4e#4422',
  ].join('\n'))
  assert.deepEqual(result, {
    ignored: 9,
    groups: [
      { unit: 'e', count: 3, min: 10, max: 17, median: 12 },
      { unit: 'd', count: 2, min: 1.5, max: 2, median: 1.75 },
      { unit: 'c', count: 1, min: 3, max: 3, median: 3 },
    ],
  })
})

const now = Date.parse('2026-10-18T02:30:00+08:00')
const at = '2026-10-18 02:00:00'
const divine = { name: '神圣石', english: 'Divine Orb', unit: 'e', buy: 102, sell: 100, at, suspect: false }
const chaos = { name: '混沌石', english: 'Chaos Orb', unit: 'e', buy: 5, sell: 4, at, suspect: false }
const mirror = { name: '卡兰德的魔镜', english: 'Mirror of Kalandra', unit: 'd', buy: 10, sell: 9, at, suspect: false }
const board = { rows: [divine, chaos, mirror], season: 'test', cached: false }
const quote = (name, amount, unit, rows = board.rows) => currencyQuote({ ...board, rows }, name, amount, unit, now)

test('bid/ask direction and multiplication for native, reciprocal and cross exchange', () => {
  assert.deepEqual(quote('神圣石', 3), { buy: 306, sell: 300, at, unit: 'e', warnings: [] })
  assert.deepEqual(quote('崇高石', 100), { buy: 1, sell: 100 / 102, at, unit: 'd', warnings: [] })
  assert.deepEqual(quote('卡兰德的魔镜', 2, 'e'), { buy: 2040, sell: 1800, at, unit: 'e', warnings: [] })
  assert.deepEqual(quote('卡兰德的魔镜', 2, 'c'), { buy: 510, sell: 360, at, unit: 'c', warnings: [] })
  assert.deepEqual(quote('Divine Orb', 2, 'c'), { buy: 51, sell: 40, at, unit: 'c', warnings: [] })
  const half = quote('混沌石', 1, 'd', [chaos, { ...divine, sell: 0 }])
  assert.equal(half.buy, null)
  assert.equal(half.sell, 4 / 102)
})

test('missing, ambiguous, abnormal, dated and invalid records never produce fresh bid/ask', () => {
  const invalid = [quote('神圣', 1), quote('神圣石', 0), quote('神圣石', 1, 'd'),
    quote('神圣石', 1, 'e', [divine, divine]), quote('神圣石', 1, 'c', [divine])]
  for (const patch of [{ at: '' }, { at: '2026-10-17 20:29:59' }, { at: '2026-10-18 02:31:00' },
    { at: '2026-02-30 14:30:00' }, { suspect: true }, { sell: 123 }, { buy: 0, sell: null }]) {
    invalid.push(quote('神圣石', 1, 'e', [{ ...divine, ...patch }]))
  }
  for (const item of invalid) {
    assert.equal(item.buy, null)
    assert.equal(item.sell, null)
    assert.ok(item.warnings.length)
  }
  const old = '2026-10-17 22:30:00'
  const result = quote('卡兰德的魔镜', 1, 'e', [mirror, { ...divine, at: old }])
  assert.equal(result.at, old)
  assert.equal(result.buy, 1020)
  assert.match(result.warnings.join(' '), /超过 3 小时/)
})
