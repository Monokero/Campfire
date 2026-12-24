// Generate the distributed guide without network access. Keep audit links out of the app URL allowlist.
const fs = require('node:fs')
const path = require('node:path')
const assert = require('node:assert/strict')
const { chapters, maps, version, verified } = require('../data/poe2-cn.json')
const link = (label, url) => '[' + label + '](' + url + ')'
const db = (label, slug) => link(label, 'https://poe2db.tw/cn/' + slug)
const wiki = (slug) => link('Wiki', 'https://www.poe2wiki.net/wiki/' + slug)
const labels = new Map(chapters.map(({ act, label }) => [act, label]))
const chapter = (n) => db(labels.get(n), 'Act_' + n)
const route = (n) => link('Exiles Base', 'https://exilesbase.com/blog/poe2-act-' + n + '-walkthrough')
const sources = {
  E: (area) => route(area.act),
  DB: (area) => chapter(area.act),
  AREA: (area) => db(area.name, area.slug),
  M1: () => link('Mobalytics 版本对照', 'https://mobalytics.gg/poe-2/guides/0-5-campaign-checklist-stats-rewards-skillpoints-and-more'),
  M5: () => link('Mobalytics 第五章', 'https://mobalytics.gg/poe-2/profile/lolcohol/guides/act-5-campaign-rewards-and-permanent-buffs'),
  O5: () => link('Output Lag 第五章', 'https://outputlag.com/guides/path-of-exile-2-act-5-secrets-lumerius-gemcrust-skull-oriath/'),
  O6: () => link('Output Lag 第六章', 'https://outputlag.com/guides/path-of-exile-2-act-6-secrets-the-beast-dreams-oriana/'),
  X5: () => link('PoE2 Builds', 'https://poe2builds.wiki/guides/act-5-6-puzzles-side-quests/'),
  B: () => link('永久奖励路线', 'https://outputlag.com/guides/path-of-exile-2-permanent-campaign-buffs-rewards-checklist/'),
  SUL: () => db('亚硫酸药剂', 'Sulphite_Potion'),
  J: () => db('低等工匠石', 'Lesser_Jewellers_Orb'),
  AOR: () => db('巧匠石', 'Artificers_Orb'),
  GP: () => db('宝石匠的棱镜', 'Gemcutters_Prism'),
  PX: () => link('PoExile', 'https://poexile.com/campaign/'),
  V: () => link('矿点与船箱差异', 'https://www.vhpg.com/poe-2-lesser-jeweller-s-orb/'),
  W: (area) => wiki(area.slug === 'Traitors_Passage' ? 'Traitor%27s_Passage' : area.slug),
  WS: () => wiki('Gembloom_Skull'),
  M: () => link('Mobalytics', 'https://mobalytics.gg/poe-2/guides/campaign-loot-normal'),
  M2: () => link('Mobalytics 第二章路线', 'https://mobalytics.gg/poe-2/profile/guythatdies/guides/how-to-complete-act-2'),
  C: () => link('中文路线', 'https://www.gamersky.com/handbook/202512/2059960.shtml'),
  G: () => link('Guides of Exile', 'https://guidesofexile.com/poe2/kampagne'),
  Q: () => db('任务奖励', 'Quest'),
  A: () => db('远古誓言', 'Ancient_Vows'),
  R: () => db('祭坛机制', 'Ritual'),
  P: () => db('1.0 公告', 'Version_1.0.0'),
}

// Each key supplements the in-app PoE2DB source. Add a cross-check when adding a target.
// A reference may confirm only the location or interaction. Exceptions are recorded below.
const checks = {
  'river-chest': 'W E',
  wolf: 'E G',
  'clearfell-stash': 'W M E',
  devourer: 'W M',
  'mud-support': 'E M',
  'grelwood-witch': 'W M E',
  brambleghast: 'W M E',
  'rust-king': 'W M',
  ervig: 'W M E',
  hood: 'E G',
  lachlann: 'W M',
  sorrow: 'E',
  'ruin-ring': 'W M',
  'praetor-treasure': 'W',
  'praetor-blood': 'E',
  'consort-trove': 'W M E',
  crow: 'W E M',
  'hunting-ritual': 'W R M C',
  'hunting-dryad': 'W E M',
  mist: 'WS M E',
  'mist-spirit': 'WS M E',
  lute: 'E G',
  'crop-circle': 'W M E',
  forge: 'E P',
  'smith-chest': 'E M Q',
  executioner: 'W M',
  leitis: 'E M',
  gallows: 'W E M',
  candle: 'W E G',
  'mad-wolf': 'E',
  'outpost-key': 'E',
  'hamlet-key': 'E',
  'village-chests': 'E',
  'crypt-key': 'E',
  'prison-key': 'E',
  'war-cache': 'W E M',
  risu: 'E G',
  bunker: 'W M',
  coin: 'W E G',
  'bell-chest': 'W E M',
  'halani-zarka': 'W M2',
  ascend: 'E G',
  queen: 'W E M',
  kabala: 'W E A',
  'keth-amulet': 'W M',
  'golden-tomb': 'W E M',
  galleria: 'W E M',
  'stone-chest': 'W E M',
  offering: 'W E M',
  water: 'E M',
  'bone-effigy': 'W E M',
  sun: 'E G A',
  tusks: 'E M',
  well: 'W E',
  vows: 'Q E G',
  ruby: 'E M',
  'titan-sword': 'W E M',
  letter: 'E M G',
  'shifting-vases': 'W E M',
  sisters: 'E M G',
  'bandit-key': 'E',
  'gate-key': 'E',
  'serpent-key': 'E',
  'temple-chests': 'E',
  'reservoir-key': 'E',
  'marsh-jeweller': 'Q E M J',
  rootdredge: 'E M',
  'hanging-tree': 'E',
  silverfist: 'E Q M',
  'ruins-camp': 'E M1',
  'jungle-grave': 'Q M1',
  venom: 'Q E M',
  'venom-artificer': 'M AOR',
  'barrens-camp': 'E M1',
  'chimera-writ': 'E M',
  'chimera-gem': 'M',
  'ravaged-camp': 'E',
  'toxic-bloom': 'E',
  'chaos-ascend': 'E',
  blackjaw: 'Q E M',
  'sanctum-nexus': 'M Q',
  paquate: 'M E',
  'waterway-bog': 'E',
  ignagduk: 'Q E M',
  'bog-spirit': 'E M',
  'bog-charm': 'E',
  'vault-route': 'E',
  forgemaster: 'Q E',
  'vault-payout': 'E AOR',
  mushrooms: 'Q E',
  ketzuli: 'E M',
  'sacrifice-core': 'Q E M',
  napuatzi: 'E M',
  'chaos-statue': 'E',
  'utzaal-idols': 'Q M',
  'aggorat-altar': 'Q E M',
  'aggorat-idols': 'Q M',
  'blind-beast': 'SUL E B',
  'kin-jeweller': 'DB E V J M1',
  'beast-skill': 'AREA E Q PX',
  'beast-pen': 'DB E M',
  'kin-piece': 'AREA E PX',
  matiki: 'E',
  'volcanic-pair': 'E M',
  'kedge-piece': 'AREA E PX',
  'kedge-ship': 'DB W E V',
  mists: 'Q E M',
  'mist-gem': 'Q E',
  'shark-fin': 'Q E M',
  crab: 'DB E M',
  'whakapanu-piece': 'AREA E PX',
  'siren-gem': 'E Q',
  pearl: 'E M',
  shore: 'DB E',
  justice: 'Q E M',
  armoury: 'E',
  'prisoner-gem': 'E PX',
  'shrike-gem': 'Q E PX',
  'shrike-piece': 'AREA E PX',
  runeforging: 'DB E PX',
  'navali-rest': 'Q E',
  tawhoa: 'Q E',
  tasalio: 'Q E',
  ngamahu: 'Q E',
  yama: 'E',
  hinekora: 'Q E M',
  'golden-bells': 'DB E M PX',
  meeting: 'E',
  marylene: 'M5 X5',
  'thief-cellars': 'E M5',
  waterwheel: 'Q E M5',
  'rafe-stash': 'E O5',
  'arena-route': 'E X5',
  veronica: 'Q E X5',
  cassius: 'O5 M5',
  statues: 'O5 E M5',
  descent: 'O5 M5',
  'crypt-route': 'E X5',
  'grave-block': 'E M5',
  blighted: 'Q E X5',
  'blight-gem': 'E X5',
  hedge: 'E M5',
  'den-route': 'E X5',
  'wine-cellar': 'E M5',
  armando: 'Q E X5',
  markers: 'E Q',
  apparatus: 'M5 O5 GP',
  exhibit: 'O5 X5',
  bedchamber: 'O5 E',
  rafe: 'E O5',
  vase: 'O5 E',
  doctrine: 'Q O5 M5',
  office: 'E',
  tithings: 'E O5',
  toll: 'M5 E',
  bureau: 'E',
  asala: 'E O6',
  kaladi: 'O6 E',
  doryani: 'E O6',
  tavakai: 'E O6',
  jade: 'E O6',
  oriana: 'E Q O6',
  essences: 'E',
  beast: 'Q PX O6',
  strongboxes: 'E',
  'witch-cauldron': 'E M',
  rathbreaker: 'Q E',
  'mine-essence': 'E',
  rattlecage: 'P E',
  'deshar-artificer': 'W E M AOR',
  'deshar-twins': 'W E M M1',
}

const priorities = ['必拿', '推荐', '可选', '探索']
const defaults = new Set(['必拿', '推荐'])
// Coverage for 1.0, counting same-name stages once and including the transition to maps.
// This independent baseline catches accidental deletions even when a guide is regenerated.
const coverage = [
  // maps, area ids, permanent groups
  [23, 23, 5],
  [27, 46, 4],
  [24, 25, 5],
  [22, 24, 9],
  [22, 24, 4],
  [9, 9, 2],
]
assert.deepEqual(chapters.map((c) => c.act), coverage.map((_, i) => i + 1))
assert.equal(new Set(labels.values()).size, chapters.length)
const keys = new Set()
const names = new Set()
const zones = new Set()
const locations = new Map()
const types = new Set(['永久', '宝石', '事件', '功能', '装备', '通货', '前置', '升华'])
const kinds = new Set(['剧情', '城镇', '支线', '条件', '赛季', '试炼'])
const quietIds = new Set(['G2_12', 'G3_17', 'G4_10', 'G6_1'])
for (const area of maps) {
  assert(labels.get(area.act) && kinds.has(area.kind) && area.tip, '地图元数据错误 ' + area.name)
  assert.match(area.slug, /^[A-Za-z0-9_]+$/)
  if (area.aliases !== undefined) assert(Array.isArray(area.aliases) && area.aliases.length > 0)
  for (const name of [area.name, ...(area.aliases ?? [])]) {
    assert(name?.trim() && name.trim() === name && !names.has(name), '重复或空地图名 ' + name)
    names.add(name)
  }
  assert(Array.isArray(area.ids) && area.ids.length > 0 && Array.isArray(area.rewards), area.name)
  for (const id of area.ids) {
    assert.match(id, /^[A-Za-z0-9_]+$/)
    assert(!zones.has(id), '重复区域编号 ' + id)
    zones.add(id)
    if (quietIds.has(id)) assert.equal(area.quiet, true, id)
  }
  if (area.quiet !== undefined) {
    assert.equal(area.quiet, true, area.name)
    assert(area.kind !== '城镇' && !area.rewards.length, '空图不能是城镇或含目标 ' + area.name)
    assert(area.ids.every((id) => quietIds.has(id)), '存在未核实为空的区域 ' + area.name)
  }
  if (area.kind === '城镇') assert.equal(area.rewards.length, 0, area.name)
  let last = -1
  for (const item of area.rewards) {
    assert(!keys.has(item.key), '重复目标 ' + item.key)
    keys.add(item.key)
    locations.set(item.key, { area, item })
    assert.match(item.key, /^[a-z]+(?:-[a-z]+)*$/)
    assert(types.has(item.type), '目标类型错误 ' + item.key)
    for (const field of ['title', 'value', 'ask', 'hint', 'answer', 'check']) {
      assert(item[field]?.trim() && !/[|\r\n]/.test(item[field]), '缺少或损坏字段 ' + item.key + '.' + field)
    }
    assert.match(item.source, /^[A-Za-z0-9_]+$/)
    const tier = priorities.indexOf(item.priority)
    assert(tier >= 0 && tier >= last, '优先级或顺序错误 ' + item.key)
    last = tier
    assert.equal(item.priority === '必拿', item.type === '永久', item.key)
    assert(item.check && [...item.check].length <= 14, '浮窗标签过长或缺失 ' + item.key)
    if (item.linked !== undefined) {
      assert(Array.isArray(item.linked) && item.linked.length > 0, item.key)
      assert.equal(new Set(item.linked).size, item.linked.length, item.key)
      const size = item.linked.length
      assert([...item.check, ...(' ' + size + '/' + size)].length <= 14, '含计数标签过长 ' + item.key)
    }
    if (item.overlayIds !== undefined) {
      const ids = item.overlayIds
      assert(Array.isArray(ids) && ids.length > 0, '浮窗区域编号列表不能为空 ' + item.key)
      assert.equal(new Set(ids).size, ids.length, '重复的浮窗区域编号 ' + item.key)
      assert(ids.every((id) => area.ids.includes(id)), '浮窗区域编号与地图不符 ' + item.key)
    }
    assert(item.source && checks[item.key], '缺少来源 ' + item.key)
    for (const ref of checks[item.key].split(' ')) assert(sources[ref], '来源索引错误 ' + ref)
  }
}
for (const key of Object.keys(checks)) assert(keys.has(key), '多余的资料索引 ' + key)

for (const { area, item } of locations.values()) {
  for (const key of item.linked ?? []) {
    const dep = locations.get(key)
    assert(dep && dep.area.act === area.act && dep.area !== area, '前置地图错误 ' + key)
    assert.equal(dep.item.type, '前置', key)
    assert(!dep.item.linked, '前置项不能嵌套 ' + key)
  }
}
assert(!zones.has('Conquerors_Lighthouse_Endgame'), '终局战场不属于剧情')
for (const [id, key] of [['G3_1', 'marsh-jeweller'], ['G4_1_1', 'kin-jeweller']]) {
  const { area, item } = locations.get(key)
  assert(area.ids.includes(id) && item.type === '通货' && item.priority === '推荐', key)
  assert(item.check.includes('低等工匠石') && item.answer.includes('技能打孔'), key)
}
assert.equal(locations.get('kedge-ship').item.priority, '探索')
assert.deepEqual(locations.get('rattlecage').item.overlayIds, ['Sanctum_1'])
assert.deepEqual(locations.get('golden-bells').item.overlayIds, ['G4_8b'])
assert.deepEqual(locations.get('jungle-grave').area.ids, ['G3_2_2'])
assert.deepEqual(locations.get('sacrifice-core').area.ids, ['G3_14'])
assert.deepEqual(locations.get('aggorat-altar').area.ids, ['G3_16'])

function references(area, item) {
  return [
    db(item.source === area.slug ? '区域' : '数据', item.source),
    ...checks[item.key].split(' ').map((code) => sources[code](area)),
  ].join(' · ')
}

const acts = [...labels.keys()]
const areasIn = (n) => maps.filter((m) => m.act === n)
for (const act of acts) {
  const areas = areasIn(act)
  const permanent = areas.flatMap((m) => m.rewards).filter((r) => r.type === '永久')
  assert.deepEqual([areas.length, areas.flatMap((m) => m.ids).length, permanent.length], coverage[act - 1], labels.get(act))
  assert.equal(permanent.filter((r) => r.value === '武器组天赋点 +2').length, 2, labels.get(act))
}
const rows = maps.flatMap((area) => area.rewards.map((item) => ({ area, item })))
const count = (areas, choices) =>
  areas.flatMap((m) => m.rewards).filter((r) => choices.has(r.priority)).length
function summary(label, areas) {
  const items = areas.flatMap((m) => m.rewards)
  const fields = [
    label,
    areas.length,
    areas.flatMap((m) => m.ids).length,
    areas.filter((m) => m.rewards.length).length,
    items.length,
    ...priorities.map((tier) => items.filter((r) => r.priority === tier).length),
    count(areas, defaults),
    items.filter((r) => r.type === '宝石').length,
  ]
  return '| ' + fields.join(' | ') + ' |'
}

const lines = [
  '# 篝火 · 国服第 1–6 章剧情地图手册',
  '',
  '适用《流放之路：降临》' + version + ' 系列。最近一次资料核对日期为 ' + verified + '。按国服简中地图名合并同名实例，含城镇、条件地图和赛季战场。',
  '',
  '在「置顶清单」的「浮窗显示类别」中选择要看的内容。默认显示**必拿**和**推荐**。必拿指常规永久奖励，始终纳入浮窗。推荐包括功能解锁、前置、首次升华和容易错过的宝石等。**可选**适合顺路拿取，**探索**包括隐藏机关、赛季战场和待核实的事件。后三类可单独开关，完整地图清单不受影响。',
  '',
  '| 章节 | 地图 | 区域编号 | 有勾选项的地图 | 总项数 | 必拿 | 推荐 | 可选 | 探索 | 默认项数 | 宝石项数 |',
  '|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|',
  ...acts.map((n) => summary(chapter(n), areasIn(n))),
  summary('合计', maps),
  '',
  '宝石是按类型另做的统计，已包含在四个优先级中。' +
    maps.filter((m) => m.rewards.some((r) => defaults.has(r.priority))).length +
    ' 张地图有默认目标。只记录进图、未勾选或未列出某项，都不能证明奖励漏领或不存在。以下是首轮推进的核对线索，不能据此推断重置地图后会再次掉落。',
  '',
  '## 技能加孔、装备打孔与宝石品质',
  '',
  '| 目标 | 物品 | 拿法与用途 |',
  '|---|---|---|',
  '| 技能打孔 | ' + sources.J() + ' | 第三章飞沙沼泽清奥洛克篝火的守卫，点火堆边的木篮。第四章亲眷岛沿外圈找厄运矿井废弃矿营，检查化石岩层。把不足 3 个的技能辅助插槽增至 3 个。 |',
  '| 继续增加辅助孔 | ' + db('高等工匠石', 'Greater_Jewellers_Orb') + '、' + db('完美工匠石', 'Perfect_Jewellers_Orb') + ' | 分别增至 4 个、5 个。未核到这两种通货的常规剧情固定获取点。 |',
  '| 装备打孔 | ' + sources.AOR() + ' | 给符合条件的装备添加增幅器插槽。查第一章铁匠之箱，第二章战争储备、被遗忘的躯壳，第三章蠕动与逝去、乌扎尔的宝藏。 |',
  '| 技能品质 | ' + sources.GP() + ' | 第五章神主庄园查古灵装置。提升技能品质，辅助孔数不变。 |',
  '',
  '落锚湾的废船仅作探索提示。高等工匠石的贫民窟传闻没有列为待办。以上按目标类型区分，装备自带的技能是否可用工匠石，以通货实际提示为准。',
  '',
  '## 永久奖励速查',
  '',
  '每章两组武器组天赋，共 24 点。第三章还要在祭坛用匕首，第四章涉及迷雾之书和辛格拉的文身。专精之书每本给 2 点可按武器组分配的天赋点。普通天赋提示和武器组提示可能指向同一本书。升华、重置点数和宝石分开核对。',
  '',
  '| 章 | 区域 | 永久收益 | 核对方法 | 资料 |',
  '|---|---|---|---|---|',
]
for (const { area, item } of rows.filter(({ item }) => item.type === '永久')) {
  lines.push('| ' + [area.act, db(area.name, area.slug), '**' + item.value + '**', item.answer, references(area, item)].join(' | ') + ' |')
}

for (const n of acts) {
  const title = labels.get(n)
  lines.push(
    '',
    '## ' + title + '逐图速查',
    '',
    '地图名链接到简中区域页。按探索路线编排，分支顺序可调。仅当游戏给出对应任务时，再参考条件或赛季区域。',
    '',
    '| 地图 | 类别 | 核对项目 | 容易遗漏的点 |',
    '|---|---|---|---|',
  )
  for (const area of areasIn(n)) {
    const targets = area.rewards.map((r) => '【' + r.priority + '】' + r.check).join('<br>') ||
      (area.kind === '城镇' ? '城镇交付' : area.quiet ? '无特别关注' : '本图暂无单列待办')
    const names = [db(area.name, area.slug), ...(area.aliases ?? []).map((name) => '别名 ' + name)].join('<br>')
    lines.push('| ' + [names, area.kind, targets, area.tip].join(' | ') + ' |')
  }
  lines.push(
    '',
    '### ' + title + '其他目标的领取步骤与来源',
    '',
    '| 地图 | 分类 | 目标与收益 | 做法 | 对照资料 |',
    '|---|---|---|---|---|',
  )
  for (const { area, item } of rows.filter(({ area, item }) => area.act === n && item.type !== '永久')) {
    lines.push('| ' + [
      db(area.name, area.slug),
      item.priority + ' · ' + item.type,
      '**' + item.title + '**<br>' + item.value,
      item.answer,
      references(area, item),
    ].join(' | ') + ' |')
  }
}

lines.push(
  '',
  '## 资料核对与版本差异',
  '',
  '地图名、区域编号与任务步骤按 PoE2DB 的' + acts.map(chapter).join('、') + '和逐图简中资料核对。' +
    sources.P() + '新增第五章、第六章，旧间章奖励不再叠加。第一至四章的旧攻略只用于仍能对上的地标和流程。' +
    '社区路线用于补充触发方式、掉落和错过的位置。各来源可能只支持其中一部分，见下方取舍。赛季战场另查' +
    db('瓦瑞克的分区对话', 'Varric') + '及' + db('战斗召唤', 'A_Call_to_Arms') +
    '。资料核对不等于在国服逐项实测。掉落、赛季条件和任务进度以当前角色为准。',
  '',
  '统计按地图名合并不同阶段，包含故事路线、支线、试炼、条件区、赛季战场和通关后的第一个过渡城镇。与官方新场景计数口径不同。已合并哈拉尼之门、德莎尔、丝克玛试炼、不祥村庄、阿拉斯塔、纳卡努和暮光瞭望塔的同名区域。混沌大殿与混沌试炼各有入口编号和区域页，分别记录。无畏战车之痕按额外区域页保留。',
  '',
  '只有' + maps.filter((m) => m.quiet).map((m) => db(m.name, m.slug)).join('、') + '目前经区域事件表与对应章节路线交叉核对，按「无特别关注」处理。这仅表示没有单列的易漏固定目标，正常推进仍要完成主线。另有 ' +
    maps.filter((m) => !m.rewards.length && !m.quiet && m.kind !== '城镇').length + ' 张写作「本图暂无单列待办」，包括有交互的入口、在别图统一勾选的交付、可进入条件有疑问的区域和缺少可核实独立收益的战场。不能据此断定没有奖励。城镇只给交付线索。',
  '',
  '### 第一章',
  '',
  '- **猎场**的驱灵祭坛给4级未切割的技能宝石，树精法阵给1级未切割的辅助宝石。' +
    db('技能', 'Uncut_Skill_Gems') + '、' + db('辅助', 'Uncut_Support_Gems') + '与' +
    db('精魂', 'Uncut_Spirit_Gem') + '是三类宝石。茂棘深林的精魂宝石和精魂上限提升同属一次使用徽记的收益。分两行方便检查背包，永久奖励只计一次。',
  '- **韧木森林**的异生荆棘和女巫小屋以' + chapter(1) + '区域说明、' + wiki('The_Grelwood') +
    '和' + sources.M() + '交叉核对。较早的[路线页](https://mobalytics.gg/poe-2/guides/campaign-layout-act-1)对等级和类别有出入。',
  '- **荒野符文石**虽列在' + db('猎场', 'Hunting_Grounds') + '，但[0.5.5 补丁](https://poe2db.tw/us/Version_0.5.5)将符文赛季外的探险解锁放在第四章。' +
    '阴森网道、猎场、欧甘农地的符文石，以及失落陵寝和巨人之颅相关的' + db('符文猎手', 'The_Runeseeker') + '路线暂不设目标。',
  '- **盘根幽穴**仅核到' + db('区域和兜帽密师的请求', 'Root_Hollow') + '，常规入口待查。韧木森林的亡命信使、红谷的暗淡骷髅、永恒园林的骑士之墓等赛季事件尚缺稳定收益证据，暂不列入清单。' +
    '茂棘深林的' + db('不祥雕像', 'Ominous_Altars') + '任务文本与奖励表有出入，保留找芬恩的提示。',
  '',
  '### 第二章',
  '',
  '- **瓦斯提里外沿**兼具战斗与营地功能。' + db('勇者可得前', 'Earning_Passage') + '列5级技能宝石，与' + route(2) +
    '一致，' + sources.M() + '所列6级未采用。核对一次后勾选，回访不重复领。',
  '- **哈拉尼之门**的7级技能宝石按' + db('腐化的痕迹', 'The_Trail_of_Corruption') + '第二章第 22–23 步、' + chapter(2) +
    '和' + sources.M2() + '（2026-12-10 更新）核对。沙暴挡路后回商队找扎卡领取。后续制作号角的三份材料另有奖励。' +
    '浮窗只在从叛徒小径可达的[战斗区](https://www.poe2wiki.net/wiki/The_Halani_Gates)（`G2_3`）列出这一项，其他同名区域和商队不显示。' +
    '区域编号不能证明是首次进入或已触发沙暴。领到后在地图清单搜索「7级技能宝石」即可勾选，同一档案只记一次。',
  '- **丝克玛试炼**首次击败惊响囚笼会掉未切割的精魂宝石，见[1.0 配套说明](https://poe2db.tw/cn/Version_1.0.0)和' + route(2) +
    '。首杀宝石只在第一层战斗区（`Sanctum_1`）显示，入口、前室与高层不列。**德莎尔**有多个实例，' + wiki('Deshar') + '和' + route(2) +
    '记载警戒的双子对应巨灵币、被遗忘的躯壳对应巧匠石。两项只在列有对应事件的 `G2_8` 显示。',
  '- **失落之城**鎏金密室的精魂宝石有6级和7级记载。**掩埋的殿堂**石箱、**长毛象荒原**白岩雕像和三条材料任务所给的辅助宝石也有等级分歧。仅标类别，物品等级不能直接当作宝石等级。' +
    '**怀念之阶**的瓮在' + wiki('Path_of_Mourning') + '和' + sources.M() + '记为技能宝石，' + route(2) + '记为辅助宝石，只列探索。',
  '- **远古誓言**采用' + db('当前任务选项', 'Quest') + '的咒符栏和充能或持续时间加成。克斯的部族遗物随机掉落，' +
    route(2) + '另列失落之城和掩埋的殿堂。三个地点不重复计数。**无畏战车之痕**只核到' +
    db('与商队相连的区域页', 'The_Dreadnoughts_Wake') + '，未当作必经战斗。',
  '- **待查的赛季事件**包括莫丹采石场的拉希达、莫丹矿场的墓中侍僧、克斯的遇险商人、长毛象荒原的奥格和德莎尔的高塔的蝗虫之主。' +
    route(2) + '标记了位置，具体收益仍待查证。战场宝库只核对钥匙或开箱动作，不指定箱内物品。',
  '',
  '- **长毛象荒原**的低等工匠石有' + route(2) + '的旧符文事件记载，但' + db('当前区域表', 'Mastodon_Badlands') +
    '只列白岩雕像、深渊与奥格，无法证实当前国服可重复该路线。暗光走廊是入口，功能在灵魂之井核对。',
  '',
  '### 第三章',
  '',
  '- **飞沙沼泽**的' + db('奥洛克篝火', 'Sandswept_Marsh') + '、' + sources.Q() + '所写的阿扎克库营火均指向木篮奖励，' + route(3) + '与' + sources.M() + '均有说明。只列一枚，未假设刷新地图可以重复拿。',
  '- **马特兰水道**现连通阿扎卡泥沼。' + db('坟冢遗珍', 'The_Matlan_Waterways') + '含塞尔维的线索，' + sources.M1() + '说明丛林墓地的腰带与泥沼入口已迁至水道。旧路线中丛林废墟的腰带不重复列。丛林废墟、滋孽荒原两处困厄营地分别核对手套、靴子。',
  '- **熔火宝库**按' + db('乌扎尔的宝藏', 'Treasures_of_Utzaal') + '记11级技能宝石及锻造大师工作台，早期路线的10级、重铸台仅供辨认旧称。阿扎卡泥沼的徽记按' + sources.Q() + '的宝石枯朽徽记记录，避免与茂棘深林的宝石盛放徽记混淆。',
  '- **乌扎尔与阿戈拉特**是过去的区域。奉献之核为随机前置，两个区域都能找，祭坛只在阿戈拉特核对。混沌大殿负责投战书，升华在混沌试炼核对。神秘避难所保留探险线索，不保证常规开放。',
  '',
  '### 第四章',
  '',
  '- **亲眷岛**矿点按' + chapter(4) + '的厄运矿井、旧路线的化石岩层及' + sources.M1() + '的外围互动点指路。' + db('盲眼凶兽任务', 'The_Blind_Beast') + '与' + sources.SUL() + '对应闪电抗性和12级技能宝石。旧路线写的额外2点天赋不采纳，按' + db('黑雾弥漫', 'Dark_Mists') + '在旅途终点核对。',
  '- **落锚湾**的' + wiki('Kedge_Bay') + '能证实废船箱，' + route(4) + '与旧区域攻略提到低等工匠石，但' + sources.V() + '将它列为反馈点。不能据此保证当前版本固定掉落。四份藏宝图按' + db('符文猎手', 'The_Runeseeker') + '先交丹宁，再按当前角色进度找马克鲁或罗德里。',
  '- **亡者之境**的三份文身各选一项。按三条考验任务和' + sources.Q() + '上方的物品表核对敏捷配闪电、智慧配冰霜、力量配火焰。白之雅玛的银币用于进入命运试炼，天赋只在取得并使用辛格拉的文身时计一次。',
  '- **阿拉斯塔**仅在通向挖掘场、有黄金钟铃的战斗实例（`G4_8b`）列敲钟。路线对两座钟能否同领说法不一。**纳卡努**前后阶段用途不同，鲨鱼鳍还可按任务在君锋镇交，统一在瓦卡帕努岛核对。',
  '',
  '### 第五章与第六章',
  '',
  '- **费欧普洛斯贫民窟**的' + db('奥瑞亚围城', 'The_Siege_of_Oriath') + '也写作费欧普罗斯贫民窟。' + sources.PX() + '转述个别创作者的高等工匠石说法，未查到独立证据。孤儿院和厄希亚的位置可查，不建议为此重刷。',
  '- **神主庄园**的宝石匠的棱镜和贵族阳台的钟声奖励参考' + sources.M5() + '。展柜、寝宫、图书馆机关另核' + sources.O5() + '。食鼠者以' + db('任务步骤', 'The_Rat_Eater') + '为准，暂未证实13级精魂宝石是固定收益。',
  '- **梦魇枢纽**按' + sources.Q() + '、' + sources.O6() + '及' + sources.PX() + '记录通关后的2点天赋。' + db('湮灭边缘', 'The_Edge_of_Oblivion') + '列出战后对话与前往金字塔避难所的动作，未标书的具体发放时刻。故提醒查看背包、与多里亚尼交谈，避难所不另计。任务亦称塔庙避难所，该区实际编号为 `G_Endgame_Town`，不扩展至终局刷图。',
  '- 第三至五章的瓦瑞克战场可核到部分首领和攻防流程，缺乏各战场独立固定实用奖励的可靠依据，保留路线。尤其' + db('暮光瞭望塔', 'Twilight_Watchtower') + '仅收录三处剧情编号，排除同名终局实例。',
  '',
  '## 在篝火中使用',
  '',
  '- 在「地图清单」搜索地名、事件或宝石名称。先看线索，也可以点「查看领取步骤」或「让篝火引导我」。「到过」只看本局新加载的区域。「待办」包括手动标记未领的目标和本局到过仍未勾选的目标。',
  '- 日志只能确认进入区域，无法确认拿取、使用或交付。换角色后请核对档案名，待确认时可以手选。已完成和跳过的项目退出提醒，想重查可改为「待核对」。',
  '- 回城自动核对只针对近期到过的永久目标。默认最多看过去 30 分钟，回城稍候再询问，每次最多一项，遵守静音和冷却。主动标记「还没领」会开启 10 分钟回城提醒窗口，关闭自动核对也可使用。',
  '',
)
fs.writeFileSync(path.resolve(__dirname, '../docs/poe2-act1-2.md'), lines.join('\n'))
