import { useState, type ReactNode } from 'react'
import {
  ArrowLeft, ArrowRight, BookOpen, Check, ChevronRight, Copy, FileInput, FilePlus2,
  Link2Off, MessageSquarePlus, Pencil, Pin, Plus, Route, Scale, Trash2,
} from 'lucide-react'
import { IconButton } from '../../Controls'
import { plan, stage, type Act, type Plan, type Stage, type State, type Tools } from './types'

export type Edit = (value: Plan) => void
export function Current({ state, go, edit, act, pin, askAdvisor }: Tools & { edit: Edit; pin: () => void; askAdvisor?: () => void }) {
  const active = state.plans.find((p) => p.id === state.active)
  const current = active?.stages[active.done]
  const hasFile = !!(state.target || state.current)
  const unavailable = !state.verified || state.storageError
  return <>
    <div className="bd-card">
      {active ? <>
        <div className="bd-between">
          <strong>{active.title}</strong>
          <small>{current
            ? [current.level && '目标 ' + current.level + ' 级', current.phase || '阶段 ' + (active.done + 1)].filter(Boolean).join(' · ')
            : '已完成 ' + active.stages.length + ' 个阶段'}</small>
        </div>
        {current ? <>
          {current.node && <b className="bd-focus">{current.node}</b>}
          {current.condition && <p>前置　{current.condition}</p>}
          {!!current.attributes.length && <p className="bd-goal">目标　{current.attributes.join('　·　')}</p>}
          {current.upgrade && <p>换装　{current.upgrade}</p>}
        </> : <p>这份路线已经走完。可在「我的路线」里切回旧阶段。</p>}
        <div className="bd-actions">
          <button onClick={() => edit(active)}><Pencil />编辑路线</button>
          {current && <button className="primary" onClick={pin}><Pin />贴到右侧</button>}
          {current && askAdvisor && <IconButton className="bd-push" label="用于提问"
            tip="仅带入可识别的阶段目标，核对后再决定是否发送" onClick={askAdvisor}><MessageSquarePlus /></IconButton>}
          {current && <IconButton className={askAdvisor ? '' : 'bd-push'} label="完成本阶段"
            tip={active.done + 1 === active.stages.length ? '标记路线完成' : '完成本阶段，进入下一步'}
            onClick={() => act({ type: 'progress', id: active.id!, done: active.done + 1 })}><Check /></IconButton>}
        </div>
      </> : <>
        <strong>{state.storageError ? '路线文件无法打开' : state.plans.length ? '暂未绑定路线' : '你下一步想追什么？'}</strong>
        <p>{state.storageError ? '请在管理中清空本档 BD 后重建。'
          : !state.verified ? '请先在「冒险与地图」确认当前角色。现在可以临时导入构筑。'
          : state.plans.length ? '从我的路线中选一份，或单独新建。'
          : '写下想点的大点、目标属性和换装顺序，随时贴在游戏旁。'}</p>
        <div className="bd-actions">
          {state.plans.length > 0
            ? <button className="primary" onClick={() => go('routes')}><BookOpen />选择路线</button>
            : <button className={unavailable ? '' : 'primary'} disabled={unavailable} onClick={() => edit(plan())}><Plus />新建路线</button>}
          <button className={unavailable ? 'primary' : ''} onClick={() => go('import')}><FileInput />导入构筑</button>
        </div>
      </>}
    </div>
    <div className="tool-list">
      {(active || hasFile) && <button onClick={() => go('import')}><FileInput />目标和当前<small>{hasFile
        ? [state.target && '目标 ' + state.target.level + ' 级', state.current && '当前快照 ' + state.current.level + ' 级'].filter(Boolean).join(' · ')
        : '导入 PoB2'}</small><ChevronRight /></button>}
      <button onClick={() => go(state.report ? 'report' : 'compare')}><Scale />换装对比
        <small>{state.report ? '上次结果' : state.installed ? '本机计算' : '可选 PoB2'}</small><ChevronRight /></button>
      {!unavailable && <button onClick={() => go('routes')}><BookOpen />我的路线
        <small>{state.plans.length ? '阶段、切换与解绑' : '选用模板'}</small><ChevronRight /></button>}
    </div>
  </>
}

function StageForm({ value, change }: { value: Stage; change: (parts: Partial<Stage>) => void }) {
  function updateAttr(i: number, text: string) {
    const attributes = Array.from({ length: 3 }, (_, a) => a === i ? text : value.attributes[a] ?? '')
    change({ attributes })
  }
  return <>
    <div className="bd-pair">
      <label>阶段名称<input value={value.phase} maxLength={24} placeholder="如 过渡期"
        onChange={e => change({ phase: e.target.value })} /></label>
      <label>目标等级<input type="number" min={1} max={100} step={1} value={value.level ?? ''} placeholder="1–100"
        onChange={e => change({ level: e.target.value === '' ? null : Number(e.target.value) })} /></label>
    </div>
    <label>下一步大点<input value={value.node} maxLength={28} placeholder="想点的天赋或近期目标"
      onChange={e => change({ node: e.target.value })} /></label>
    <div className="bd-stack">
      <span>目标属性 <small>按优先级，最多 3 项</small></span>
      <div className="bd-attrs">
        {['如 火抗 75%', '第二项', '第三项'].map((p, i) =>
          <input key={i} value={value.attributes[i] || ''} maxLength={12} aria-label={'目标属性 ' + (i + 1)}
            placeholder={p} onChange={e => updateAttr(i, e.target.value)} />)}
      </div>
    </div>
    <details open={!!(value.upgrade || value.condition)} className="bd-fold">
      <summary>前置条件与换装顺序</summary>
      <div className="bd-stack">
        <label>前置条件<input value={value.condition} maxLength={90} placeholder="点这个大点前，要核对什么"
          onChange={e => change({ condition: e.target.value })} /></label>
        <label>换装顺序<textarea aria-label="换装顺序" rows={2} maxLength={110} value={value.upgrade} placeholder="按优先顺序写在一行"
          onChange={e => change({ upgrade: e.target.value.replaceAll('\n', ' ') })} /></label>
      </div>
    </details>
  </>
}

export function Editor({ initial, go, act, confirm }: Pick<Tools, 'go' | 'act' | 'confirm'> & { initial: Plan }) {
  const [value, set] = useState(initial)
  const [index, choose] = useState(Math.min(initial.done, initial.stages.length - 1))
  const update = (v: Partial<Plan>) => set(old => ({ ...old, ...v }))
  const change = (v: Partial<Stage>) => update({ stages: value.stages.map((s, i) => i === index ? { ...s, ...v } : s) })
  const empty = value.stages.findIndex(s => !s.node.trim() && !s.attributes.some(a => a.trim()) && !s.upgrade.trim())
  function remove() {
    update({ stages: value.stages.filter((_, i) => i !== index), done: value.done - Number(index < value.done) })
    choose(Math.max(index - 1, 0))
  }
  function add() {
    if (value.done === value.stages.length) update({ done: value.stages.length })
    choose(value.stages.length)
    update({ stages: [...value.stages, stage()] })
  }
  return <form className="bd-stack" onSubmit={e => {
    e.preventDefault()
    if (empty >= 0) return choose(empty)
    act({ type: 'save', plan: value }, () => go('home'))
  }}>
    <label>路线名称<input name="title" value={value.title} required maxLength={40} placeholder="如 火闪打 · 刷图"
      onChange={e => update({ title: e.target.value })} /></label>
    <details className="bd-fold" open={!!(value.skill || value.link || value.notes || value.budget)}>
      <summary>核心技能、预算与攻略</summary>
      <div className="bd-stack">
        <div className="bd-pair">
          <label>核心技能<input value={value.skill} maxLength={48} onChange={e => update({ skill: e.target.value })} /></label>
          <label>预算<input value={value.budget} maxLength={32} onChange={e => update({ budget: e.target.value })} /></label>
        </div>
        <label>攻略链接 <small>只存地址，不联网</small><input type="url" placeholder="https://" value={value.link}
          maxLength={480} onChange={e => update({ link: e.target.value })} /></label>
        <label>路线笔记<textarea aria-label="路线笔记" value={value.notes} rows={3} maxLength={480} placeholder="版本、适用范围、升级过程…"
          onChange={e => update({ notes: e.target.value })}/></label>
      </div>
    </details>
    <div className="bd-actions bd-stages">
      <span>阶段</span>
      {value.stages.map((s, i) => <button key={i} type="button" aria-pressed={index === i}
        aria-label={'编辑阶段 ' + (i + 1) + (s.phase ? ' ' + s.phase : '')} onClick={() => choose(i)}>{i + 1}</button>)}
      {value.stages.length < 6 && <IconButton label="添加阶段" onClick={add}><Plus /></IconButton>}
      {value.stages.length > 1 && <IconButton className="bd-push" label="移除本阶段" onClick={() =>
        confirm('移除阶段 ' + (index + 1) + '？', '保存前可返回放弃修改。', remove)}><Trash2 /></IconButton>}
    </div>
    <StageForm key={index} value={value.stages[index]} change={change} />
    {empty >= 0 && <p>阶段 {empty + 1} 至少填一项大点、目标属性或换装步骤。</p>}
    <div className="bd-actions bd-footer">
      <small>仅保存到本机当前角色</small>
      <button className="primary bd-push" disabled={!value.title.trim() || empty >= 0} type="submit"><Check />保存并选用</button>
    </div>
  </form>
}

// A portable route intentionally excludes the profile ID, plan ID, snapshot
// data and all progress. Clipboard access stays under normal user gestures.
function readTemplate(raw: string): Plan | undefined {
  try {
    if (raw.length > 8192) return
    const data = JSON.parse(raw)
    const fields = ['title', 'skill', 'link', 'notes', 'budget'] as const
    if (data.format !== 'campfire-route-1' || fields.some(f => typeof data[f] !== 'string')) return
    if (!Array.isArray(data.stages) || !data.stages.length || data.stages.length > 6) return
    const result = plan()
    for (const f of fields) result[f] = data[f]
    result.stages = data.stages.map((s: Stage) => {
      if (![s.phase, s.node, s.condition, s.upgrade].every(x => typeof x === 'string')
        || !Array.isArray(s.attributes) || s.attributes.length > 3 || s.attributes.some(a => typeof a !== 'string')
        || (s.level !== null && (!Number.isInteger(s.level) || s.level < 1 || s.level > 100))) throw new Error()
      return { phase: s.phase, level: s.level, node: s.node, condition: s.condition, attributes: s.attributes, upgrade: s.upgrade }
    })
    return result
  } catch { return }
}

function Template({ value, edit }: { value: Plan | undefined; edit: Edit }) {
  const [raw, set] = useState('')
  const decoded = raw ? readTemplate(raw) : undefined
  const exported = value && JSON.stringify({
    format: 'campfire-route-1', title: value.title, skill: value.skill, budget: value.budget,
    stages: value.stages, notes: value.notes, link: value.link,
  })
  return <details className="bd-fold">
    <summary>复用路线模板</summary>
    <div className="bd-stack">
      {exported && <>
        <p>点选后按 Ctrl+C。含路线笔记和链接，请先核对。不含角色、快照与进度。</p>
        <textarea rows={3} readOnly value={exported} onFocus={e => e.target.select()} aria-label="选中的路线模板"/>
      </>}
      <label>粘贴模板<textarea aria-label="粘贴模板" rows={2} value={raw} maxLength={8192} onChange={e => set(e.target.value)} /></label>
      {raw && !decoded && <p>请选择篝火导出的完整路线文本。</p>}
      <button disabled={!decoded} onClick={() => decoded && edit(decoded)}><Copy />新建独立副本</button>
    </div>
  </details>
}

export function Routes({ state, act, edit, confirm }: Tools & { edit: Edit }) {
  const selected = state.plans.find(p => p.id === state.active)
  const [level, setLevel] = useState(state.manualLevel?.toString() || '')
  return <>
    <div className="bd-between">
      <small>{state.plans.length} / 8 份 · 按角色保存</small>
      <button disabled={state.plans.length >= 8} onClick={() => edit(plan())}><FilePlus2 />新建路线</button>
    </div>
    {state.plans.map(p => {
      const current = selected === p
      const progress = (done: number) => act({ type: 'progress', id: p.id!, done })
      return <div key={p.id} className="bd-card">
        <div className="bd-between">
          <strong>{p.title}</strong>
          <small>{current ? '选用中' : '未绑定'} · 完成 {p.done}/{p.stages.length}</small>
        </div>
        {(p.skill || p.budget) && <p>{[p.skill, p.budget && '预算 ' + p.budget].filter(Boolean).join(' · ')}</p>}
        {current && <div className="bd-actions">
          <IconButton label="回到上一阶段" disabled={p.done === 0} onClick={() => progress(p.done - 1)}><ArrowLeft /></IconButton>
          <select className="bd-grow" aria-label="当前阶段" value={p.done} onChange={e => progress(Number(e.target.value))}>
            {p.stages.map((s, i) => <option key={i} value={i}>{i + 1}　{s.phase || s.node || s.attributes[0] || '换装'}</option>)}
            <option value={p.stages.length}>全部完成</option>
          </select>
          <IconButton label="完成本阶段" disabled={p.done === p.stages.length} onClick={() => progress(p.done + 1)}><ArrowRight /></IconButton>
        </div>}
        <div className="bd-actions">
          <button onClick={() => act({ type: 'select', id: current ? null : p.id })}>
            {current ? <><Link2Off />解绑</> : <><Route />选用</>}
          </button>
          <IconButton label={'编辑 ' + p.title} onClick={() => edit(p)}><Pencil /></IconButton>
          <IconButton label={'删除 ' + p.title} className="bd-push" onClick={() => confirm('删除这份路线？', '将删除本角色的「' + p.title + '」和进度。', () => act({ type: 'delete', id: p.id! }))}><Trash2 /></IconButton>
        </div>
      </div>
    })}
    <details className="bd-fold">
      <summary>当前等级　{state.manualLevel ? state.manualLevel + ' 级 · 手填' : state.level ? state.level + ' 级 · 已识别' : '待核对'}</summary>
      <form className="bd-stack" onSubmit={e => { e.preventDefault(); act({ type: 'level', level: level ? Number(level) : null }) }}>
        <p>手填后优先采用这个等级。清空可恢复自动识别。阶段进度由你手动确认。</p>
        <div className="bd-actions">
          <input className="bd-grow" type="number" min={1} max={100} step={1} value={level} aria-label="手填当前等级" placeholder="1–100"
            onChange={e => setLevel(e.target.value)} />
          <button type="submit"><Check />保存等级</button>
        </div>
      </form>
    </details>
    <Template value={selected} edit={edit}/>
  </>
}
