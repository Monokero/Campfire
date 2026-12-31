import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { ArrowLeft, HardDrive, Route, X } from 'lucide-react'
import { Dialog, IconButton } from '../../Controls'
import { showPin } from '../pins/api'
import { Current, Editor, Routes } from './Routes'
import { Compare, ImportPanel, Manage } from './Snapshots'
import { Results } from './Report'
import { plan, request, type Act, type PanelProps, type Plan, type Source, type State, type Tools, type View } from './types'
import './builds.css'

const titles: Record<View, string> = {
  home: 'BD 顾问', routes: '我的路线', edit: '编辑路线',
  import: '目标和当前', compare: '换装对比', manage: '管理 BD', report: '试算结果',
}
const readable = (error: unknown) => {
  const text = typeof error === 'string' ? error : error instanceof Error ? error.message : ''
  return /^[\p{Script=Han}]/u.test(text) ? text.slice(0, 110) : '无法连接 BD 顾问，请检查后台版本。'
}

export function BuildsPanel(props: PanelProps) {
  // Switching the character, chat or session discards the entire editor,
  // including any pasted text, confirmations, pending callbacks and old result.
  return <Session key={props.scope} {...props} />
}

function Session({ scope, close, onAdvisor }: PanelProps) {
  const [state, set] = useState<State>()
  const [view, open] = useState<View>('home')
  const [error, fail] = useState('')
  const [note, showNote] = useState('')
  const [source, choose] = useState<Source>('target')
  const [editing, setEdit] = useState<Plan>(plan)
  const [busy, setBusy] = useState(false)
  const [modal, ask] = useState<{ question: string; note: string; submit: () => void }>()
  const live = useRef(true)
  const serial = useRef(0)
  const locked = useRef(false)
  const body = useRef<HTMLDivElement>(null)
  const previousJob = useRef<string | null>(null)

  function go(where: View) {
    fail(''); showNote(''); ask(undefined)
    if (where === 'compare' && view === 'home' && state?.current) choose('current')
    if (where === 'report' && state?.report) choose(state.report.source)
    open(where)
  }
  function edit(value: Plan) {
    setEdit(value); go('edit')
  }
  const act: Act = (op, success) => {
    if (locked.current || !live.current) return
    const quiet = op.type === 'status'
    const key = ++serial.current
    if (!quiet) {
      locked.current = true
      setBusy(true); fail(''); showNote('')
    }
    void request(scope, op).then(result => {
      if (!live.current || key !== serial.current) return
      if (result.job) previousJob.current = result.job.task
      if (previousJob.current && !result.job) {
        if (previousJob.current === 'run' && result.report && view === 'compare') {
          choose(result.report.source); open('report')
        }
        if (previousJob.current === 'install' && result.installed) showNote('计算器已就绪。')
        previousJob.current = null
      }
      if (view === 'report' && !result.report) {
        open('compare')
        if (quiet) showNote('上次结果已失效，请重新选择构筑。')
      }
      if (op.type === 'level') showNote('本角色的等级设置已保存。')
      const { ticket: _ticket, ...state } = result
      set(state)
      return success?.(result)
    }).catch(e => {
      if (!live.current || key !== serial.current) return
      fail(readable(e))
      if (quiet) set(undefined)
    }).finally(() => {
      if (!quiet && live.current && key === serial.current) {
        locked.current = false
        setBusy(false)
      }
    })
  }

  useEffect(() => {
    live.current = true
    act({ type: 'status' })
    return () => { live.current = false; serial.current++ }
  }, [])
  useEffect(() => {
    if (!state) return
    const interval = state.job ? 360 : 2500
    const timer = setTimeout(() => act({ type: 'status' }), interval)
    return () => clearTimeout(timer)
  }, [state, busy, view])
  useLayoutEffect(() => {
    const root = body.current
    if (root) {
      root.scrollTop = 0
      root.focus({ preventScroll: true })
    }
  }, [view])
  useEffect(() => {
    if (!note) return
    const timer = setTimeout(() => showNote(''), 3600)
    return () => clearTimeout(timer)
  }, [note])

  function question(kind: 'route' | 'report') {
    if (!state?.verified || !onAdvisor) return
    act({ type: 'question', kind }, latest => {
      const same = kind === 'route'
        ? state.active === latest.active && state.level === latest.level && state.manualLevel === latest.manualLevel &&
          JSON.stringify(state.plans) === JSON.stringify(latest.plans)
        : !!state.report && JSON.stringify(state.report) === JSON.stringify(latest.report)
      if (!latest.ticket || !same || !latest.verified) {
        fail('内容已经变化，请核对后再试。')
        return
      }
      return onAdvisor(latest.ticket)
    })
  }
  const askAdvisor = onAdvisor && state?.verified && !state.storageError && !state.job
    ? () => question(view === 'report' ? 'report' : 'route') : undefined
  function share(text: string, fromResult = true) {
    // Re-check the scope and lifetime immediately before handing data to
    // another surface. A comparison superseded or expired in the meantime
    // must not appear as the new character's recommendation.
    act({ type: 'next' }, latest => {
      if (fromResult) {
        if (!latest.report || JSON.stringify(latest.report) !== JSON.stringify(state?.report)) {
          fail('试算结果已经变化，请重新核对。')
          return
        }
      } else if (!latest.next || latest.next !== text) {
        fail('阶段目标已经变化，请重新核对。')
        return
      }
      void showPin({ text }, 'right', scope).then(() => {
        if (live.current) showNote('已贴到右侧，回到游戏可见。')
      }).catch(e => { if (live.current) fail(readable(e)) })
    })
  }

  const confirm: Tools['confirm'] = (question, note, submit) => ask({ question, note, submit })
  const tools = state && { state, act, go, confirm }
  const back = () => go(view === 'report' ? 'compare' : 'home')
  const title = view === 'edit' && !editing.id ? '新建路线' : titles[view]
  return <Dialog title={title} icon={<Route />} close={close} headerAction={
    view === 'home'
      ? <IconButton label="管理 BD" tip="计算器与本档数据" onClick={() => go('manage')}><HardDrive /></IconButton>
      : <IconButton label={view === 'report' ? '返回换装对比' : '返回 BD 顾问'} onClick={back}><ArrowLeft /></IconButton>
  }>
    <div className="builds">
      {state?.job && <div className="bd-progress">
        <span role="status">{state.job.phase} {state.job.percent !== null && state.job.percent + '%'}</span>
        <button disabled={busy} onClick={() => act({ type: 'cancel', id: state.job!.id })}><X />取消</button>
      </div>}
      {(error || state?.problem || note) && <div role="status" className={'bd-message ' + (error || state?.problem ? 'bd-warn' : '')}>
        {error || state?.problem || note}
        {!state && <button onClick={() => { fail(''); act({ type: 'status' }) }}>重新连接</button>}
      </div>}
      <div className="bd-body" tabIndex={-1} ref={body} aria-busy={busy} inert={busy}>
        {!state && !error && <p>正在读取本档路线…</p>}
        {state && tools && <>
          {view === 'home' && <Current {...tools} edit={edit} pin={() => state.next && share(state.next, false)} askAdvisor={askAdvisor}/>}
          {view === 'edit' && <Editor {...tools} initial={editing}/>}
          {view === 'routes' && <Routes {...tools} edit={edit}/>}
          {view === 'import' && <ImportPanel {...tools} edit={edit} source={source} choose={choose}/>}
          {view === 'compare' && <Compare {...tools} source={source} choose={choose}/>}
          {view === 'manage' && <Manage {...tools}/>}
          {view === 'report' && state.report && <Results report={state.report} go={go} share={share} askAdvisor={askAdvisor}/>}
        </>}
      </div>
    </div>
    {modal && <Dialog title={modal.question} close={() => ask(undefined)}>
      <p>{modal.note}</p>
      <div className="buttons">
        <button onClick={() => ask(undefined)}>取消</button>
        <button className="primary" onClick={() => { ask(undefined); modal.submit() }}>确认</button>
      </div>
    </Dialog>}
  </Dialog>
}
