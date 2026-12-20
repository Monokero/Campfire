// Generate the shareable guide from the same local records as the daemon and workbench.
const fs = require('node:fs')
const path = require('node:path')
const { maps, version, verified } = require('../data/poe2-cn.json')
const link = (name, slug) => '[' + name + '](https://poe2db.tw/cn/' + slug + ')'
const lines = [
  '# 篝火 · 国服第一章与第二章地图手册',
  '',
  '适用《流放之路：降临》' +
    version +
    ' 系列。资料核对日期为 ' +
    verified +
    '。按中文地图名合并同名实例。第一章 23 个名称，第二章 27 个，含城镇、条件区域和赛季战场。',
  '',
  '## 先查这 9 项永久奖励',
  '',
  '第一章有 5 项，第二章有 4 项。四本专精之书合计提供 8 点可按武器组分配的天赋点。不要把同一奖励的两种日志提示相加。普通天赋、升华点数和重置点数分开计算。',
  '',
  '| 章 | 区域与区域数据 | 可核对的收益 | 取得方式 | 任务或数值依据 |',
  '|---|---|---|---|---|',
]
for (const a of maps)
  for (const r of a.rewards)
    if (r.type === '永久') {
      lines.push(
        '| ' +
          a.act +
          ' | ' +
          link(a.name, a.slug) +
          ' | **' +
          r.value +
          '** | ' +
          r.answer +
          ' | ' +
          link(r.title, r.source) +
          ' |',
      )
    }
lines.push(
  '',
  '## 还有 8 项容易混淆的前置、功能与升华',
  '',
  '| 地点 | 项目 | 用途 | 核对方法 |',
  '|---|---|---|---|',
)
for (const a of maps)
  for (const r of a.rewards)
    if (r.type !== '永久') {
      lines.push(
        '| ' +
          link(a.name, a.slug) +
          ' | ' +
          link(r.title, r.source) +
          ' | ' +
          r.type +
          ' · ' +
          r.value +
          ' | ' +
          r.answer +
          ' |',
      )
    }
for (const n of [1, 2]) {
  const title = n === 1 ? '第一章' : '第二章'
  lines.push(
    '',
    '## ' + title + '逐图速查',
    '',
    '顺序按探索路线编排，支路先后可调。点击地图名查看对应的简中区域资料。标为条件或赛季的地图只在遇到相应事件时参考。',
    '',
    '| 地图 | 类别 | 永久数值奖励或其他目标 | 容易错过的点 |',
    '|---|---|---|---|',
  )
  for (const a of maps.filter((a) => a.act === n)) {
    const reward =
      a.rewards.map((r) => '【' + r.type + '】' + r.title + ' · ' + r.value).join('<br>') ||
      '未查到独立永久奖励'
    const extra =
      a.kind === '赛季'
        ? ' ' + link('对话', 'Varric')
        : a.name === '失落陵寝'
          ? ' ' + link('事件', 'The_Runeseeker')
          : ''
    lines.push(
      '| ' + link(a.name, a.slug) + ' | ' + a.kind + ' | ' + reward + ' | ' + a.tip + extra + ' |',
    )
  }
}
lines.push(
  '',
  '## 在篝火中使用',
  '',
  '- 在「地图清单」里按章节和关键词搜索。「到过」只统计本局新加载的区域。「待办」包括你标记还没领的项目和本局到过但尚未勾选的项目。它不代表你一定漏了什么。',
  '- 去过有永久奖励的地图后，篝火会在 30 分钟内的回城机会中挑一项询问。回到克里费尔营地、阿杜拉的商队或众神高原，等满 8 秒再检查。每次最多一项，遵守全局冷却和静音。新切图立即取消当前倒计时，已提醒的项目本局不再自动询问。',
  '- 可关闭「回城核对可能遗漏的奖励」，只保留明确标记的地图待办。你主动标记「还没领」后会开一个 10 分钟的回城提醒窗口，后续主动重标可再提醒一次。永久奖励在自动模式下还可由真实新访问触发。历史记录不会单独排队。',
  '- 角色档案只记手动勾选，换角色请手动选另一个档案。想撤销勾选可点「待核对」。已完成或跳过的项目不再排队。三份档案共用自动核对开关。',
  '- 可输入「第一章有哪些永久奖励」「克斯有什么容易漏的」「德莎尔的高塔有什么奖励」。也可点「让篝火引导我」，按需要再问一条线索。',
  '',
  '## 资料取舍与边界',
  '',
  '- 区域名、首领和区域代码以 ' +
    link('PoE2DB 第一章', 'Act_1') +
    '、' +
    link('第二章', 'Act_2') +
    ' 及其逐图数据页为主，已与本机出现过的国服日志名称比对。哈拉尼之门有多个实例代码，按同一名称处理。第二章另收录商队相连的 ' +
    link('无畏战车之痕', 'The_Dreadnoughts_Wake') +
    '，不把它列为必经区域。',
  '- 数值优先查 ' +
    link('任务固定与选项奖励', 'Quest') +
    ' 和对应区域目标文本。' +
    link('巨人之谷', 'Valley_of_the_Titans') +
    ' 的两个选项都有一个咒符栏，另选充能或持续时间。' +
    link('德莎尔的高塔', 'The_Spires_of_Deshar') +
    ' 的雷抗来自神龛。旧版攻略对这些点有出入，请以本机当前任务和天赋界面复核。',
  '- 路线交叉参考 [Guides of Exile 战役路线](https://guidesofexile.com/poe2/kampagne) 和 [国服第一章资料表](https://poe2cn.caimogu.cc/chapters/Act1.html)。赛季战场核对 ' +
    link('瓦瑞克的分区对话', 'Varric') +
    '。这些是社区和游戏数据整理，非腾讯官方逐图通关证明。',
  '- 本机日志只能证明区域加载。副本随机生成，不提供固定方向、坐标或必定掉落的承诺。未确认的区域与单纯奖励提示都不能自动勾选，数据不确定的项目不参与主动提醒。',
  '',
)
fs.writeFileSync(path.resolve(__dirname, '../docs/poe2-act1-2.md'), lines.join('\n'))
