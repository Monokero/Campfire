import { MessageSquarePlus, Pin, RefreshCcw } from 'lucide-react'
import { IconButton } from '../../Controls'
import { display, slots, sourceName, type Metrics, type Report, type Tools } from './types'

type Stat = [keyof Metrics, string, string?]
const numbers: Stat[] = [
  ['totalDps', '主技能直击 DPS'], ['combinedDps', '综合 DPS'], ['speed', '技能频率', '/秒'],
  ['life', '生命'], ['availableLife', '可用生命'], ['selfHit', '单次自伤'],
  ['regen', '生命回复', '/秒'], ['leech', '生命偷取', '/秒'], ['energyShield', '能量护盾'],
  ['effectiveLife', '有效生命'], ['physicalHit', '物理单次承伤'], ['fireHit', '火焰单次承伤'],
  ['armour', '护甲'], ['evasion', '闪避'], ['block', '格挡', '%'], ['movement', '移速加成', '%'],
  ['fireResist', '火焰抗性', '%'], ['coldResist', '冰霜抗性', '%'], ['lightningResist', '闪电抗性', '%'], ['chaosResist', '混沌抗性', '%'],
  ['strength', '力量'], ['reqStr', '力量需求'], ['dexterity', '敏捷'], ['reqDex', '敏捷需求'],
  ['intelligence', '智慧'], ['reqInt', '智慧需求'],
]
const pretty = new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 2, useGrouping: false })
const fmt = (n: number | null, unit = '') => n === null ? '—' : pretty.format(n) + unit
const diff = (a: number, b: number, unit = '') => (b > a ? '+' : '') + fmt(b - a, unit === '%' ? ' 个百分点' : unit)
const caveat = '不计嵌珠和自动得球，不能代表实战续航。'

function summary(report: Report) {
  const { before, after, conditions: c } = report
  const m = after ?? before
  const scope = (report.source === 'target' ? '目标' : '当前快照') + ' · ' + c.level + ' 级 · ' + display(c.skill)
  const entries: string[] = []
  if (after) {
    const seen = new Set<string>()
    const change = (key: keyof Metrics, label: string, unit = '') => {
      const a = before[key], b = after[key]
      if (a !== null && b !== null && a !== b && !seen.has(key)) {
        entries.push(label + ' ' + diff(a, b, unit))
        seen.add(key)
      }
    }
    if (report.slot === 'Boots') change('movement', '移速', '%')
    change('totalDps', '直击 DPS')
    change('life', '生命')
    change('fireResist', '火抗', '%')
    for (const [key, name, unit] of numbers) change(key, name, unit)
  }
  const headline = after ? entries.slice(0, 3).join(' · ') || '已列指标无变化'
    : ['生命 ' + fmt(m.life), '直击 DPS ' + fmt(m.totalDps)].join(' · ')
  let hazard = ''
  if (m.selfHit !== null && m.selfHit > 0 && m.availableLife !== null) {
    const margin = m.availableLife - m.selfHit
    hazard = '自伤 ' + fmt(m.selfHit) + '，' + (margin > 0 ? '仅按可用生命余 ' + fmt(margin)
      : margin === 0 ? '等于可用生命' : '高于可用生命 ' + fmt(-margin))
    if ((m.energyShield || 0) > 0) hazard += '（未计护盾）'
  } else if (c.skill === 'Infernal Step') hazard = '自伤待核'
  const title = report.slot ? slots[report.slot] + ' · ' + display(report.from || '') + ' → ' + report.to?.split(' · ').map(display).join(' · ') : '基线'
  const note = [scope + ' · ' + title, headline, hazard, c.oroLimited ? caveat : '按当前模拟配置估算，实际触发和回复待核。'].filter(Boolean).join('\n')
  return { scope, headline, title, hazard, note }
}

export function Results({ report, go, share, askAdvisor }: Pick<Tools, 'go'> & {
  report: Report; share: (text: string) => void; askAdvisor?: () => void
}) {
  const { scope, headline, title, hazard, note } = summary(report)
  const { after, before, conditions: c } = report
  return <>
    <div className="bd-card">
      <div className="bd-between"><strong>{scope}</strong><small>{c.oroLimited ? '静态估算' : '本机模拟'}</small></div>
      <p>{title}</p>
      <b className="bd-focus">{headline}</b>
      {hazard && <p className="bd-warn">{hazard}</p>}
      {c.oroLimited && <p className="bd-warn">{caveat}</p>}
      <div className="bd-actions">
        <button className="primary" onClick={() => share(note)}><Pin />贴到右侧</button>
        <button onClick={() => go('compare')}><RefreshCcw />再算一次</button>
        {askAdvisor && <IconButton label="用于提问" className="bd-push"
          tip="带入快照和敌人等级、数值与限制，发送前可删改" onClick={askAdvisor}>
          <MessageSquarePlus />
        </IconButton>}
      </div>
    </div>
    <div className="bd-stack">
      <strong>试算条件</strong>
      <p>{sourceName[report.source]} · {display(c.class)} · {c.ascendancy === 'None' ? '未升华' : display(c.ascendancy)} · {display(c.skill)}{c.skillLevel && ' ' + c.skillLevel + ' 级'}<br/>
        {c.boss} {c.monsterLevel} 级 · 武器组 {c.weaponSet}
        {c.dual ? ' · 双持' : ''}{c.flames !== null && (c.flames > 0 || c.skill === 'Infernal Step') && ' · 奉献之焰 ' + fmt(c.flames) + ' 层'}<br/>
        {[c.weapon1, c.weapon2].filter(Boolean).map(display).join(' + ') || '空手'}
      </p>
      {after && <small>已还原原装备并复算，数值一致。</small>}
      <ul>{report.warnings.filter(w => !w.includes('不计嵌珠')).map(w => <li key={w}>{w}</li>)}</ul>
    </div>
    <table>
      <caption>数值明细　— 表示没有可靠读数</caption>
      <thead><tr><th>指标</th><th>基线</th>{after && <><th>替换后</th><th>差值</th></>}</tr></thead>
      <tbody>{numbers.map(([key, label, unit]) => {
        const a = before[key], b = after?.[key] ?? null
        const changed = a !== null && b !== null && a !== b
        return <tr className={changed ? 'bd-changed' : ''} key={key}>
          <th scope="row">{label}{unit === '/秒' && ' /秒'}</th>
          <td>{fmt(a, unit === '%' ? unit : '')}</td>
          {after && <>
            <td>{fmt(b, unit === '%' ? unit : '')}</td>
            <td>{a === null || b === null ? '—' : diff(a, b, unit === '%' ? unit : '')}</td>
          </>}
        </tr>
      })}</tbody>
    </table>
    <details className="bd-fold">
      <summary>技术详情</summary>
      <p>PoB2 {c.version} · 树 {c.tree} · {fmt(report.elapsedMs / 1000)} 秒<br/>
        计算进程已退出{report.peakBytes != null && ' · 峰值工作集 ' + fmt(report.peakBytes / 1048576) + ' MiB'}</p>
      <p>{c.class} · {c.ascendancy} · {c.skill}（{c.skillId}）<br/>
        {[c.weapon1,c.weapon2].filter(Boolean).join(' + ') || '空手'}</p>
    </details>
  </>
}
