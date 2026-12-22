// Generate the distributed guide without network access. Keep audit links out of the app URL allowlist.
const fs = require('node:fs')
const path = require('node:path')
const assert = require('node:assert/strict')
const { maps, version, verified } = require('../data/poe2-cn.json')
const link = (label, url) => '[' + label + '](' + url + ')'
const db = (label, slug) => link(label, 'https://poe2db.tw/cn/' + slug)
const wiki = (slug) => link('Wiki', 'https://www.poe2wiki.net/wiki/' + slug)
const chapter = (n) => db('第' + (n === 1 ? '一' : '二') + '章', 'Act_' + n)
const route = (n) => link('Exiles Base', 'https://exilesbase.com/blog/poe2-act-' + n + '-walkthrough')
const sources = {
  E: (area) => route(area.act),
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
}

const priorities = ['必拿', '推荐', '可选', '探索']
const defaults = new Set(['必拿', '推荐'])
const keys = new Set()
for (const area of maps) {
  let last = -1
  for (const item of area.rewards) {
    assert(!keys.has(item.key), '重复目标 ' + item.key)
    keys.add(item.key)
    const tier = priorities.indexOf(item.priority)
    assert(tier >= 0 && tier >= last, '优先级或顺序错误 ' + item.key)
    last = tier
    assert.equal(item.priority === '必拿', item.type === '永久', item.key)
    assert(item.check && [...item.check].length <= 14, '浮窗标签过长或缺失 ' + item.key)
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

function references(area, item) {
  return [
    db(item.source === area.slug ? '区域' : '数据', item.source),
    ...checks[item.key].split(' ').map((code) => sources[code](area)),
  ].join(' · ')
}

const acts = [...new Set(maps.map((m) => m.act))]
const areasIn = (n) => maps.filter((m) => m.act === n)
const rows = maps.flatMap((area) => area.rewards.map((item) => ({ area, item })))
const count = (areas, choices) =>
  areas.flatMap((m) => m.rewards).filter((r) => choices.has(r.priority)).length
function summary(label, areas) {
  const items = areas.flatMap((m) => m.rewards)
  const fields = [
    label,
    areas.length,
    areas.filter((m) => m.rewards.length).length,
    items.length,
    ...priorities.map((tier) => items.filter((r) => r.priority === tier).length),
    count(areas, defaults),
    items.filter((r) => r.type === '宝石').length,
  ]
  return '| ' + fields.join(' | ') + ' |'
}

const lines = [
  '# 篝火 · 国服第一章与第二章地图手册',
  '',
  '适用《流放之路：降临》' + version + ' 系列。最近一次资料核对日期为 ' + verified + '。按国服简中地图名合并同名实例，含城镇、条件地图和赛季战场。',
  '',
  '在「置顶清单」的「浮窗显示类别」中选择要看的内容。默认显示**必拿**和**推荐**。必拿指常规永久奖励，始终纳入浮窗。推荐包括功能解锁、前置、首次升华和容易错过的宝石等。**可选**适合顺路拿取，**探索**包括隐藏机关、赛季战场和待核实的事件。后三类可单独开关，完整地图清单不受影响。',
  '',
  '| 章节 | 地图 | 有勾选项的地图 | 总项数 | 必拿 | 推荐 | 可选 | 探索 | 默认项数 | 宝石项数 |',
  '|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|',
  ...acts.map((n) => summary(chapter(n), areasIn(n))),
  summary('合计', maps),
  '',
  '宝石是按类型另做的统计，已包含在四个优先级中。' +
    maps.filter((m) => m.rewards.some((r) => defaults.has(r.priority))).length +
    ' 张地图有默认目标。只记录进图、未勾选或未列出某项，都不能证明奖励漏领或不存在。以下是首轮推进的核对线索，不能据此推断重置地图后会再次掉落。',
  '',
  '## 永久奖励速查',
  '',
  '专精之书每本给 2 点可按武器组分配的天赋点。普通天赋提示和武器组提示可能指向同一本书。升华、重置点数和宝石分开核对。',
  '',
  '| 章 | 区域 | 永久收益 | 核对方法 | 资料 |',
  '|---|---|---|---|---|',
]
for (const { area, item } of rows.filter(({ item }) => item.type === '永久')) {
  lines.push('| ' + [area.act, db(area.name, area.slug), '**' + item.value + '**', item.answer, references(area, item)].join(' | ') + ' |')
}

for (const n of acts) {
  const title = n === 1 ? '第一章' : '第二章'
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
    const labels = area.rewards.map((r) => '【' + r.priority + '】' + r.check).join('<br>') || '仅提示'
    lines.push('| ' + [db(area.name, area.slug), area.kind, labels, area.tip].join(' | ') + ' |')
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
  '地图名、目标和任务步骤以 PoE2DB 的' + chapter(1) + '、' + chapter(2) + '和逐图简中资料为起点，另用英文区域页核对译名。' +
    '社区路线用于补充触发方式、掉落和错过的位置。各来源可能只支持其中一部分，见下方取舍。赛季战场另查' +
    db('瓦瑞克的分区对话', 'Varric') + '及' + db('战斗召唤', 'A_Call_to_Arms') +
    '。资料核对不等于在国服逐项实测。掉落、赛季条件和任务进度以当前角色为准。',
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
    '一致，' + sources.M() + '所列6级未采用。此处只给路线提示，避免回访时误报。',
  '- **哈拉尼之门**的7级技能宝石按' + db('腐化的痕迹', 'The_Trail_of_Corruption') + '第二章第 22–23 步、' + chapter(2) +
    '和' + sources.M2() + '（2026-12-10 更新）核对。沙暴挡路后回商队找扎卡领取。后续制作号角的三份材料另有奖励。' +
    '浮窗只在从叛徒小径可达的[战斗区](https://www.poe2wiki.net/wiki/The_Halani_Gates)（`G2_3`）列出这一项，其他同名区域和商队不显示。' +
    '区域编号不能证明是首次进入或已触发沙暴。领到后在「全部 50 图」搜索「7级技能宝石」即可勾选，同一档案只记一次。',
  '- **丝克玛试炼**首次击败惊响囚笼会掉未切割的精魂宝石，见[1.0 配套说明](https://poe2db.tw/cn/Version_1.0.0)和' + route(2) +
    '。入场和通过不同层都可能识别为试炼，保留原有升华项，首杀只写入提示。**德莎尔**也有多个实例，' + wiki('Deshar') + '和' + route(2) +
    '记载警戒的双子对应巨灵币、被遗忘的躯壳对应巧匠石。两项仅作提示。',
  '- **失落之城**鎏金密室的精魂宝石有6级和7级记载。**掩埋的殿堂**石箱、**长毛象荒原**白岩雕像和三条材料任务所给的辅助宝石也有等级分歧。仅标类别，物品等级不能直接当作宝石等级。' +
    '**怀念之阶**的瓮在' + wiki('Path_of_Mourning') + '和' + sources.M() + '记为技能宝石，' + route(2) + '记为辅助宝石，只列探索。',
  '- **远古誓言**采用' + db('当前任务选项', 'Quest') + '的咒符栏和充能或持续时间加成。克斯的部族遗物随机掉落，' +
    route(2) + '另列失落之城和掩埋的殿堂。三个地点不重复计数。**无畏战车之痕**只核到' +
    db('与商队相连的区域页', 'The_Dreadnoughts_Wake') + '，未当作必经战斗。',
  '- **待查的赛季事件**包括莫丹采石场的拉希达、莫丹矿场的墓中侍僧、克斯的遇险商人、长毛象荒原的奥格和德莎尔的高塔的蝗虫之主。' +
    route(2) + '标记了位置，具体收益仍待查证。战场宝库只核对钥匙或开箱动作，不指定箱内物品。',
  '',
  '## 在篝火中使用',
  '',
  '- 在「地图清单」搜索地名、事件或宝石名称。先看线索，也可以点「查看领取步骤」或「让篝火引导我」。「到过」只看本局新加载的区域。「待办」包括手动标记未领的目标和本局到过仍未勾选的目标。',
  '- 日志只能确认进入区域，无法确认拿取、使用或交付。换角色后请核对档案名，待确认时可以手选。已完成和跳过的项目退出提醒，想重查可改为「待核对」。',
  '- 回城自动核对只针对近期到过的永久目标。默认最多看过去 30 分钟，回城稍候再询问，每次最多一项，遵守静音和冷却。主动标记「还没领」会开启 10 分钟回城提醒窗口，关闭自动核对也可使用。',
  '',
)
fs.writeFileSync(path.resolve(__dirname, '../docs/poe2-act1-2.md'), lines.join('\n'))
