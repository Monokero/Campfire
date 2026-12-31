import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import {
  Check, CircleHelp, Crosshair, ExternalLink, Flag, Keyboard, Minus, PinOff, Shield, Swords,
  Trash2, X,
} from 'lucide-react'
import { Dialog, IconButton } from '../../Controls'
import {
  candidates, chapters, names, options, request, source, spot, tags,
  type Enemy, type Formation, type Op, type Squad, type Status,
} from './api'
import { useReference } from './Reference'
import { takeTacticsCrop, type Crop } from './crop'
export { stageTacticsCrop } from './crop'
import './tactics.css'

type Props = {
  scope: string
  close: () => void
  onDraft: (text: string) => void
  draftBusy: boolean
  material?: { kind: 'rows' | 'crop'; ticket: string; until: number }
}

export function TacticsPanel(props: Props) {
  return <Panel key={props.scope} {...props} />
}

function Panel({ scope, close, material }: Props) {
  const [state, set] = useState<Status>()
  const [problem, warn] = useState('')
  const [about, help] = useState(false)
  const [busy, wait] = useState(false)
  const serial = useRef(0)
  const pending = useRef(false)
  const seen = useRef('')
  const take = (accept: (crop: Crop) => void) => {
    if (!state || material?.kind !== 'crop' || seen.current === material.ticket) return
    seen.current = material.ticket
    const crop = takeTacticsCrop(scope, state.scene, { ...material, kind: 'crop' })
    if (crop) accept(crop)
    else warn('裁图已失效，请重新选择。')
  }
  const reading = useRef(false)
  const poll = async () => {
    if (pending.current || reading.current) return
    reading.current = true
    const n = ++serial.current
    try {
      const response = await request(scope, { type: 'status' })
      if (serial.current === n) set(response)
    } catch {
      if (serial.current === n) set(undefined)
    } finally {
      reading.current = false
    }
  }
  useEffect(() => {
    void poll()
    const id = setInterval(poll, 750)
    return () => { clearInterval(id); serial.current++ }
  }, [scope])
  async function send(op: Op) {
    if (!state || pending.current) return
    const n = ++serial.current
    pending.current = true
    wait(true)
    warn('')
    try {
      const response = await request(scope, op, state.revision)
      if (serial.current === n) set(response)
    } catch {
      if (serial.current === n) {
        set(undefined)
        warn('未能应用本次修改，请核对当前场次。')
      }
    } finally {
      if (serial.current === n) { pending.current = false; wait(false) }
    }
  }
  return (
    <Dialog title="赛季战术" icon={<Swords />} close={close} headerAction={
      <IconButton label="战术依据与使用说明" aria-expanded={about} onClick={() => help(!about)}>
        <CircleHelp />
      </IconButton>}>
      <section className="tactics">
        {about && <div className="tac-about">
          <strong>瓦尔克拉斯征服者 · 国服 1.0</strong>
          <p>只核对本场看见的兵种。列号从左数，人数不明可留空。进图仍可调整，确认已开战才会贴出目标。换图、切换档案或结束本场即清空。</p>
          <p>我方只选本场出阵的兵种，仓库里没上阵的不选。主城填写的阵容，限两分钟内直接进入同名战场时核对一次。</p>
          <p>游戏中按 Ctrl+Shift+T 打开面板。看到「我已开战」后按此键确认当前阵容，战时再按撤回。只改变篝火提示，不操作游戏。裁图仅本地对照，关闭即清除，最长两分钟。</p>
          {state && <button role="switch" aria-checked={state.hotkey} disabled={busy}
            onClick={() => void send({ type: 'hotkey', enabled: !state.hotkey })}>
            <Keyboard />游戏内快捷键 · 本次运行{state.hotkey ? '开启' : '关闭'}
          </button>}
          <div>PoE2DB 简中
            {[false, true].map(mission => <button key={String(mission)} onClick={() =>
              source(mission).catch(() => warn('资料页未能打开。'))}>
              {mission ? '战场参考' : '兵卡机制'} <ExternalLink/>
            </button>)}
          </div>
        </div>}
        {problem && <span role="alert">{problem}</span>}
        {state ? <Encounter key={state.scene} state={state} busy={busy} send={send}
          ticket={material?.ticket} take={take}/> :
          <p>正在连接本机战术服务…</p>}
      </section>
    </Dialog>
  )
}

type Send = (op: Op) => Promise<void>

function Encounter({ state: s, busy, send, ticket, take }: {
  state: Status; busy: boolean; send: Send; ticket?: string; take: (accept: (crop: Crop) => void) => void
}) {
  const { map, detected, formation: f, context, combat, expired } = s
  const [editing, edit] = useState<number>()
  const ref = useReference()
  useLayoutEffect(() => { take(ref.accept) }, [ticket])
  const match = context === 'field' && map === detected
  const live = match || context === 'manual'
  const candidate = candidates[map]
  const canFight = live && f.rows.some(Boolean) && Object.values(f.allies).some(Boolean)
  const preview = (patch: Partial<Formation>) => send({ type: 'preview', formation: { ...f, ...patch } })
  const modify = (index: number) => {
    if (!expired && editing === undefined) void send({ type: 'edit' })
    edit(index)
  }
  function confirmPair() {
    const rows = f.rows.slice()
    rows[1] = { kind: 'archer', count: 25 }
    rows[2] = { kind: 'archer', count: 34 }
    void preview({ rows })
  }
  const pair = map === '不祥村庄' && !f.rows[1] && !f.rows[2]
  const tip = context === 'loading' ? '正在切换区域'
    : context === 'town' ? '主城 · 战前预览'
    : context === 'other' ? '非战场 · 仅供参考'
    : context === 'manual' ? '手选战场' : match ? '当前战场' : '当前在' + detected
  const pin = s.pin === 'crowded' ? '屏幕空间不足' : s.pin === 'waiting' ? '回游戏显示'
    : s.pin === 'visible' ? '已贴出' : '贴屏不可用'
  return <>
    <div className="tac-tools">
      <select aria-label="选择战场" value={map} disabled={busy || context === 'loading'}
        onChange={e => void send({ type: 'select', map: e.target.value })}>
        <option value="" disabled>选择战场</option>
        {chapters.map(({ label, maps }) => <optgroup label={label} key={label}>
          {maps.map(name => <option value={name} key={name}>{name}</option>)}
        </optgroup>)}
      </select>
      <small>{tip}</small>
      <div className="tac-push"/>
      {map && ref.button}
      <IconButton label="主城与战场快捷提示" tip={s.hints ? '关闭主城与战场快捷提示' : '开启主城与战场快捷提示'}
        aria-pressed={s.hints && s.hotkey} disabled={busy || !s.hotkey}
        onClick={() => void send({ type: 'hints', enabled: !s.hints })}><Keyboard /></IconButton>
      {map && <IconButton label="结束本场并清空" disabled={busy}
        onClick={() => void send({ type: 'finish' })}><Flag /></IconButton>}
    </div>
    {!map ? <div className="tac-empty">
      {ref.picture || <Shield />}
      <strong>先选战场，再对照出战布阵</strong>
      <p>看到敌兵后再标记，按实际可出阵的兵种选替补。</p>
      {s.hotkey && <small>Ctrl+Shift+T · 游戏内打开</small>}
    </div> : <>
      {ref.issue && <span role="alert">{ref.issue}</span>}
      <div className={ref.picture ? 'tac-compare' : ''}>
        {ref.picture}
        <div className="tac-board">
          <div className="tac-label">
            <strong>敌军</strong>
            {pair && editing === undefined && !combat ? <>
              <small>模板待核对</small>
              <button className="tac-pair" disabled={busy} onClick={confirmPair}>
                <Check/>确认后排中间 密教射手 25 / 34
              </button>
            </> : <small>{!f.rows.some(Boolean) && candidate ? '待核对 · 留意' + names[candidate] : '从左数列，点击格子修正'}</small>}
          </div>
          {['后排', '前排'].map((label, row) => (
            <div key={label} className="tac-row">
              <small>{label}</small>
              {f.rows.slice(4 * row, 4 * row + 4).map((slot, col) => {
                const n = row * 4 + col
                return <button key={n} disabled={busy} className={slot ? 'marked' : ''}
                  aria-label={spot(n) + (slot ? ' ' + names[slot.kind] + ' ' + (slot.count ?? '人数未知') : ' 未核对')}
                  aria-expanded={editing === n} onClick={() => modify(n)}>
                  {slot ? <><span>{names[slot.kind]}</span><b>{slot.count ?? '?'}</b></> : <Minus/>}
                </button>
              })}
            </div>
          ))}
          {editing !== undefined && <Editor key={editing} index={editing} busy={busy} original={f.rows[editing]}
            cancel={() => edit(undefined)}
            save={slot => {
              const rows = f.rows.slice()
              rows[editing] = slot
              edit(undefined)
              void preview({ rows })
            }}/>}
        </div>
      </div>
      <div className="tac-friends">
        <strong>我方出阵</strong>
        {(Object.keys(tags) as (keyof typeof tags)[]).map(tag =>
          <button key={tag} disabled={busy || editing !== undefined} aria-pressed={f.allies[tag]}
            onClick={() => void preview({ allies: { ...f.allies, [tag]: !f.allies[tag] } })}>
            {tags[tag]}
          </button>)}
      </div>
      {!combat && <div className="tac-reserve">
        <label htmlFor="tac-swap">能上场且资源足够的替补</label>
        <select id="tac-swap" disabled={busy || editing !== undefined} value={f.reserve ?? ''}
          onChange={e => void preview({ reserve: e.target.value as Formation['reserve'] || null })}>
          <option value="">暂不确定</option>
          {Object.entries(options).map(([key, title]) => <option key={key} value={key}>{title}</option>)}
        </select>
      </div>}
      <div className={'tac-advice' + (combat ? ' combat' : '')} role="status">
        {combat ? <Crosshair/> : <Shield/>}
        <span>{s.advice}</span>
      </div>
      <div className="tac-controls">
        <small>{combat ? '已开战 · ' + pin : expired ? '待重新核对' : s.armed ? '回游戏按 Ctrl+Shift+T 确认' : '战前核对'}{s.remaining ? ' · ' + s.remaining + 's' : ''}</small>
        <div className="tac-push"/>
        {combat ?
          <button disabled={busy} onClick={() => void send({ type: 'dismiss' })}><PinOff/>撤回</button> :
          expired ? <button disabled={busy || editing !== undefined} onClick={() => void preview({})}><Check/>重新核对本场</button> :
          <button className="primary" disabled={!canFight || busy || editing !== undefined}
            onClick={() => void send({ type: 'confirm' })}>
            <Swords/>{live ? '确认出阵并已开战' : '进战场后再核对'}
          </button>}
      </div>
    </>}
  </>
}

function Editor({ index, original, busy, save, cancel }: {
  index: number; original: Squad | null; busy: boolean; save: (s: Squad | null) => void; cancel: () => void
}) {
  const [kind, change] = useState<Enemy | ''>(original?.kind ?? '')
  const [count, amount] = useState(original?.count?.toString() ?? '')
  const root = useRef<HTMLFormElement>(null)
  useLayoutEffect(() => { root.current?.querySelector('select')?.focus() }, [])
  return <form ref={root} className="tac-editor" onSubmit={e => {
    e.preventDefault()
    if (kind) save({ kind, count: count ? Number(count) : null })
  }}>
    <small>{spot(index)}</small>
    <select aria-label="敌方兵种" value={kind} required onChange={e => {
      change(e.target.value as Enemy)
      amount('')
    }}>
      <option value="" disabled>选兵种</option>
      {Object.entries(names).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
    </select>
    <input aria-label="人数" placeholder="人数" inputMode="numeric" pattern="[1-9][0-9]{0,3}"
      value={count} maxLength={4} onChange={e => amount(e.target.value.replace(/\D/g, ''))}/>
    <IconButton label="保存敌兵" type="submit" disabled={busy || !kind || count.startsWith('0')}><Check/></IconButton>
    {original && <IconButton label="移除敌兵" disabled={busy} onClick={() => save(null)}><Trash2/></IconButton>}
    <IconButton label="取消改动" onClick={cancel}><X/></IconButton>
  </form>
}
