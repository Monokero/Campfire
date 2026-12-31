import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { version } from '../package.json'
import {
  ArrowUp, Bell, BellOff, Brain, Check, ChevronDown, ChevronRight, CircleHelp, Clock3, Coins, Eraser, Flame,
  Footprints, Gift, History, Hourglass, House, Map, MessageCirclePlus, Moon, NotebookPen, ScrollText, Pause, Pencil, Pin, Play, Route, Power, Radio, RefreshCcw, RotateCcw, Settings2, Skull,
  Sparkles, StickyNote, Swords, Trash2, Volume2, VolumeX, X,
} from 'lucide-react'
import { attach, chat, clock, sceneScope, dispatch, type Action, type ChatCommand, type Session } from './api'
import Scenery from './Scenery'
import { Atlas, MapSummary, MapReason } from './Atlas'
import { Dialog, IconButton } from './Controls'
import { OverlayPanel } from './OverlayPanel'
import { ModelSettings } from './ModelSettings'
import { ChatHistory, Messages } from './Conversations'
import { ProfilePicker } from './ProfilePicker'
import { VoiceInput } from './features/voice'
import './theme.css'
import './shell.css'
import { usePerception } from './features/perception'
import type { Ticket as TacticsCrop } from './features/tactics/crop'
import { request as advisorRequest, searchIntent, type Material as AdvisorMaterial } from './features/advisor/api'
import { PriceDialog, PricePopup, priceWindow } from './PricePanel'

import { PinAction, PinsPanel } from './features/pins'

const AdvisorPanel = lazy(() => import('./features/advisor').then(m => ({ default: m.AdvisorPanel })))
const TacticsPanel = lazy(() => import('./features/tactics').then(m => ({ default: m.TacticsPanel })))
const BuildsPanel = lazy(() => import('./features/builds').then(module => ({ default: module.BuildsPanel })))
type Modal = 'builds' | 'advisor' | 'tactics' | 'pins' | 'reset' | 'stop' | 'update' | 'atlas' | 'model' | 'overlay' | 'price' | 'history' | 'settings' | 'explorer' | 'inspector' | 'promise'
type Send = (type: Action | ChatCommand, value?: string) => void
const locations = { town: '回到城镇', field: '野外探索', unknown: '等你报点' }
const sources = {
  watching: '日志监听中',
  paused: '日志已暂停',
  missing: '未找到日志 · 重试中',
  unavailable: '日志不可读 · 重试中',
  reopening: '正在重连',
  '': '请先退出旧版后台',
}
const rewardOptions = [
  ['unsure', '待核对', 'unsure'],
  ['pending', '还没领', 'pending'],
  ['done', '已领取', 'collected'],
  ['skipped', '先跳过', 'skip'],
] as const
const events = [
  ['explore', '我进图了', Footprints],
  ['town', '我回城了', House],
  ['loading', '切换区域', Map],
  ['death', '我阵亡了', Skull],
] as const

type PaneProps = { s: Session; send: Send }
type Expand = (modal: Modal) => void

function Reports({ s, send, open, promise }: PaneProps & { open: Expand; promise: boolean }) {
  const [draft, setDraft] = useState('')
  const [editing, edit] = useState(false)
  useEffect(() => { setDraft(''); edit(false) }, [s.campaign.revision])
  const { status, lastLevel, events: count } = s.sensing
  const paused = status === 'paused'
  return (
    <aside className="left" id="explorer" aria-label="冒险与地图">
      {!promise && <p className="map-details">{s.game}{s.sensing.area && !s.sensing.manual && (
        <> · {s.sensing.restored ? '本次登录 · 清单已恢复' : s.sensing.historical ? '上次记录' : '最近进入'}
          {' · 区域等级 ' + s.sensing.areaLevel + ' · ' + s.sensing.areaAt.slice(5, 19)}</>
      )}</p>}
      {!promise && <MapSummary s={s} send={send} browse={() => open('atlas')} />}
      <div className="block tasks">
        <details className="promise" open={promise}>
          <summary><NotebookPen />回城约定{s.note && <i />}<ChevronDown /></summary>
          {!s.note || editing ? (
            <form onSubmit={(e) => {
              e.preventDefault()
              if (!draft.trim()) return
              send('note', draft)
              setDraft('')
              edit(false)
            }}>
              <textarea
                value={draft}
                maxLength={80}
                aria-label="回城约定"
                placeholder="比如，整理仓库里的戒指"
                rows={2}
                onChange={(e) => setDraft(e.target.value)}
              />
              <div className="buttons">
                <button type="submit" className="save" disabled={!draft.trim()}><Check />记下约定</button>
                {editing && <IconButton label="取消" onClick={() => { edit(false); setDraft('') }}><X /></IconButton>}
              </div>
            </form>
          ) : (
            <div className="saved" data-pin-source>
              <p>{s.note}</p>
              <div className="buttons">
                <PinAction scope={sceneScope(s)} text={s.note} label="贴出回城约定" />
                <IconButton label="修改" tip="修改约定" onClick={() => { setDraft(s.note); edit(true) }}><Pencil /></IconButton>
                <IconButton label="取消约定" onClick={() => send('note', '')}><Trash2 /></IconButton>
              </div>
            </div>
          )}
        </details>
        {!promise && <><details className="fallback">
          <summary><Gift />手动奖励提醒{s.reward === 'pending' && <i />}<ChevronDown /></summary>
          <div className="reward-grid">
            {rewardOptions.map(([key, label, cmd]) => (
              <button key={key} aria-pressed={key === s.reward} onClick={() => send(cmd)}>{label}</button>
            ))}
          </div>
          <p className="subtle">
            {{pending: '已记下，回城时再核对。', unsure: '确认没领后才会主动提醒。', done: '已划掉，不再提醒。', skipped: '已经跳过，随时可以改。'}[s.reward]}
          </p>
        </details>
        <details className="reports">
          <summary><Footprints />手动报点<ChevronDown /></summary>
          <div className="buttons">
            {events.map(([cmd, label, Icon]) => (
              <IconButton
                key={cmd}
                label={label}
                aria-pressed={(cmd === 'explore' && s.location === 'field') || (cmd === 'town' && s.location === 'town')}
                onClick={() => send(cmd)}
              ><Icon /></IconButton>
            ))}
          </div>
        </details></>}
      </div>
      {!promise && <div className="block sensing">
        <div className="status-strip">
          <details>
            <summary className={status === 'watching' ? 'online' : ''}>
              <Radio /><span>{sources[status]}</span><ChevronDown />
            </summary>
            <div className="source">
              {status === 'watching' && <p>{count} 条新事件</p>}
              {lastLevel && <p title="最近一次升级记录，可能属于其他角色">上次升级 · {lastLevel}</p>}
              <p>同区阵亡 · 近 8 分钟　{s.deaths} 次</p>
            </div>
          </details>
          {status && (
            <IconButton label={paused ? '恢复监听' : '暂停监听'} onClick={() => send('watch', paused ? 'on' : 'off')}>
              {paused ? <Play /> : <Pause />}
            </IconButton>
          )}
        </div>
      </div>}
    </aside>
  )
}

function Preferences({ s, send, open, close }: PaneProps & { open: Expand; close: () => void }) {
  return (
    <Dialog title="设置与工具" icon={<Settings2 />} close={close}>
      <div className="tool-list">
        <nav className="tool-shelf" aria-label="游戏工具">
          <IconButton label="图文顾问" tip="比较装备、查攻略与角色偏好" aria-haspopup="dialog" onClick={() => open('advisor')}><Sparkles />图文顾问</IconButton>
          <IconButton label="BD 顾问" tip="构筑路线、导入与换装试算" aria-haspopup="dialog" onClick={() => open('builds')}><Route />BD 顾问</IconButton>
          <IconButton label="赛季战术" tip="核对兵卡与战场 · Ctrl+Shift+T" aria-haspopup="dialog" onClick={() => open('tactics')}><Swords />赛季战术</IconButton>
          <IconButton label="图文贴屏" tip="把文字或图片留在屏幕上" aria-haspopup="dialog" onClick={() => open('pins')}><StickyNote />图文贴屏</IconButton>
        </nav>
        <button aria-label="模型设置" onClick={() => open('model')}><Brain />模型设置<small>{s.deepseek?.enabled ? 'DeepSeek' : s.model ? 'Ollama' : '本地引导'}</small><ChevronRight /></button>
        <button aria-label="冒险与地图" onClick={() => open('explorer')}><Map />冒险与地图<small>档案、报点与监听</small><ChevronRight /></button>
        <button aria-label="提醒依据与记录" onClick={() => open('inspector')}><ScrollText />提醒依据与记录<small>本局轨迹</small><ChevronRight /></button>
        <hr />
        <button onClick={() => send('voice', s.voice ? 'off' : 'on')} role="switch" aria-checked={s.voice}>
          {s.voice ? <Volume2 /> : <VolumeX />}朗读提醒<small>{s.voice ? '开启' : '关闭'}</small>
        </button>
        <button onClick={() => send(s.muted ? 'unmute' : 'mute')} role="switch" aria-checked={!s.muted}>
          {s.muted ? <BellOff /> : <Bell />}主动提醒<small>{s.muted ? '已静音' : '开启'}</small>
        </button>
        <button aria-label={s.quietLeft ? '恢复提醒' : '自己试试 · 15 分钟'} onClick={() => send(s.quietLeft ? 'resume' : 'quiet')}>
          <Moon />{s.quietLeft ? '恢复提醒' : '自己试试 · 15 分钟'}
          <small>{s.quietLeft ? clock(s.quietLeft) : '暂停打扰'}</small>
        </button>
        <hr />
        <button aria-label="新一局" onClick={() => open('reset')}><RotateCcw />新一局<small>本局 {clock(s.elapsed)}</small></button>
        <button aria-label="退出工作台与后台" onClick={() => open('stop')}><Power />退出工作台与后台<small>关闭窗口后留在托盘</small></button>
        <small>篝火 · {version}</small>
      </div>
    </Dialog>
  )
}

function Status({ s, open }: {s: Session; open: Expand}) {
  const log = s.sensing
  const watching = log.status === 'watching'
  const showArea = watching && !log.manual && !!log.area
  const title = showArea ? log.area : log.loading ? '切换区域中' : !log.manual ? watching
    ? '等待区域记录' : sources[log.status] : locations[s.location]
  const source = log.restored ? '本次登录 · 清单已恢复' : log.historical ? '上次记录' : '最近进入'
  const detail = showArea ? source + ' · 区域等级 ' + log.areaLevel + ' · ' + log.areaAt.slice(5, 19)
    : log.loading ? '正在读图 · 暂停提醒' : log.manual ? '手动报点 · ' + sources[log.status] : sources[log.status]
  const badge = s.campaign.locked ? '待确认' : log.restored ? '清单已恢复' : log.historical ? '上次记录' : ''
  return (
    <div className="map-line">
      <button className="current-area" onClick={() => open('explorer')} title={detail} aria-label="冒险与地图" aria-haspopup="dialog">
        <i className={watching && (!badge || log.restored) ? 'connected' : 'idle'} />
        <span role="heading" aria-level={2}>{title}</span>
        {badge && <small>{badge}</small>}<ChevronRight />
      </button>
      <span className="divider" />
      <button className="overlay-link" onClick={() => open('overlay')} aria-haspopup="dialog" aria-label="置顶清单">
        <Pin />置顶清单
        {!!s.overlay?.pending && s.overlay.enabled && <b>{s.overlay.pending}</b>}
      </button>
    </div>
  )
}

function Conversation({ s, send, open, modal, close }: PaneProps & { open: Expand; modal: Modal | null; close: () => void }) {
  const [input, setInput] = useState('')
  const [feedback, tell] = useState('')
  const external = useRef(false)
  const field = useRef<HTMLTextAreaElement>(null)
  const scope = sceneScope(s)
  const draft = (text: string) => {
    external.current = true
    setInput(old => old.trim() ? old : text)
    requestAnimationFrame(() => field.current?.focus())
  }
  useEffect(() => {
    if (s.chat?.feedback) tell(s.chat.feedback)
  }, [s.chat])
  useEffect(() => {
    if (!feedback) return
    const timer = setTimeout(() => tell(''), 5000)
    return () => clearTimeout(timer)
  }, [feedback])
  useEffect(() => { tell('') }, [s.sensing.area, s.sensing.loading, scope])
  const [handoff, stage] = useState<{ scope: string; material?: AdvisorMaterial; query?: string; question?: string; crop?: TacticsCrop; fromBuild?: boolean }>()
  const pendingQuestion = useRef<{ text: string; until: number } | undefined>(undefined)
  const ordinary = useRef('')
  const inspect = usePerception({
    scope, signal: s.perception, onDraft: draft, hasDraft: !!input.trim(),
    onAdvisor: material => {
      const pending = pendingQuestion.current
      pendingQuestion.current = undefined
      stage({ scope, material, question: pending && pending.until > Date.now() ? pending.text : undefined })
      open('advisor')
    },
    onTactics: crop => {
      pendingQuestion.current = undefined
      stage({ scope, crop })
      open('tactics')
    },
  })
  const draftTurn = useRef(0)
  const clearTool = () => { draftTurn.current++; stage(undefined); pendingQuestion.current = undefined }
  const closeTool = () => { clearTool(); close() }
  const buildQuestion = async (ticket: string) => {
    const turn = ++draftTurn.current
    const reply = await advisorRequest(scope, { type: 'build_draft', ticket })
    if (turn !== draftTurn.current) return
    if (reply.error || !reply.draft) throw new Error(reply.error || '构筑资料已失效，请重新核对。')
    pendingQuestion.current = undefined
    stage({ scope, question: reply.draft, fromBuild: true })
    open('advisor')
  }
  useEffect(() => {
    clearTool()
    ordinary.current = ''
    if (modal === 'advisor' || modal === 'tactics' || modal === 'builds') close()
    return () => { draftTurn.current++ }
  }, [scope])
  const [blockedKey, blockKey] = useState(false)
  const [ideas, setIdeas] = useState(false)
  useEffect(() => { setInput(''); external.current = false; blockKey(false); setIdeas(false) }, [scope])
  const presets = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!ideas) return
    function dismiss(e: PointerEvent | FocusEvent) {
      if (!presets.current?.contains(e.target as Node)) setIdeas(false)
    }
    function escape(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        setIdeas(false)
        presets.current?.querySelector('button')?.focus()
      }
    }
    document.addEventListener('pointerdown', dismiss)
    document.addEventListener('focusin', dismiss)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('pointerdown', dismiss)
      document.removeEventListener('focusin', dismiss)
      document.removeEventListener('keydown', escape)
    }
  }, [ideas])
  const review = useRef(0)
  useEffect(() => () => { review.current++ }, [scope])
  const ask = async () => {
    if (input.trim() && !s.thinking) {
      const serial=++review.current
      const text=input.trim()
      const intent=ordinary.current!==input && searchIntent(text)
      if(intent) {
        const result=s.chat && await chat(s.chat.revision,{op:'review',scope,text}).catch(()=>undefined)
        if(serial!==review.current || field.current?.value!==input || document.querySelector('dialog[open]'))return
        if(!result || result.chat?.local_command===undefined || sceneScope(result)!==scope) {
          tell('未确认当前话题，没有发送。请稍后重试。')
          return
        }
        if(!result.chat.local_command) {
          if(intent==='declined') {
            tell('未联网，也没有发送给模型。')
            return
          }
          stage({scope,query:text});open('advisor');return
        }
      }
      ordinary.current=''
      if (s.chat) send({ op: external.current?'external':'typed', scope, text })
      else send('say', text)
      external.current = false
      setInput('')
    }
  }
  const cloud = s.deepseek?.enabled ? s.deepseek : null
  const attached = cloud?.context ? [
    cloud.contextHint && '「' + cloud.contextHint + '」',
    cloud.contextTurns ? '最近 ' + cloud.contextTurns + ' 轮问答' : '',
  ].filter(Boolean).join('和') : ''
  const cloudTip = cloud?.context
    ? (attached ? '自由提问会附上' + attached : '开启了连续对话') + '，点击查看设置'
    : '单轮提问不附历史。点击设置连续对话，接着刚才的攻略提醒聊'
  const watching = s.sensing.status === 'watching'
  const fresh = s.chat?.empty ?? (s.history.length === 1 && s.history[0].text.startsWith('我在。你先按'))
  return (
    <main className={fresh ? 'welcome' : 'ongoing'}>
      {fresh && <div className="welcome-camp" aria-hidden="true"><Scenery town={s.location === 'town'} /></div>}
      {fresh && (feedback ? <div className="tool-reply" role="status">{feedback}</div> : <h1>我在，慢慢说。</h1>)}
      <Status s={s} open={open} />
      {!fresh && <Messages key={s.chat?.revision} s={s} />}
      <div className="composer">
        {!fresh && feedback && <div className="tool-reply" role="status">{feedback}</div>}
        {blockedKey && <p role="alert">已拦截疑似密钥。请只在「模型设置」的密钥框中填写。</p>}
        <div className="entry">
          <textarea
            ref={field}
            onPaste={event => {
              if (event.clipboardData) inspect.paste(event)
              if (!event.defaultPrevented) external.current = true
            }}
            onDrop={() => { external.current = true }}
            rows={2}
            value={input}
            maxLength={320}
            aria-label="和篝火说话"
            onChange={(e) => {
              review.current++
              ordinary.current=''
              const blocked = /sk-[a-z0-9_-]{8,}/i.test(e.target.value)
              if (blocked || !e.target.value) external.current = false
              blockKey(blocked)
              setInput(blocked ? '' : e.target.value)
            }}
            placeholder={!cloud ? fresh ? '问问篝火，或记个回城提醒…' : '和篝火说点什么…'
              : attached ? '提问发往 DeepSeek，附上' + attached + '…'
              : cloud.context === false ? '提问发往 DeepSeek，点「单轮」可开启连续对话…'
              : '自由提问发往 DeepSeek，请勿输入隐私…'}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault()
                ask()
              }
            }}
          />
          <div className="row">
            <div className="buttons">
              {inspect.button}
              <div className="presets" ref={presets}>
                <IconButton label="常用提问" aria-expanded={ideas} onClick={() => setIdeas(!ideas)}><CircleHelp /></IconButton>
                {ideas && (
                  <div className="ideas" role="group" aria-label="常用提问">
                    <button onClick={() => { send('hint'); setIdeas(false) }}><Sparkles />帮我看看</button>
                    <button onClick={() => {
                      setIdeas(false)
                      stage({ scope, query: '国服 地狱阔步 火闪打 攻略' })
                      open('advisor')
                    }}><Brain />查火闪打攻略</button>
                    {s.campaign.toolsReady && <button onClick={() => {
                      setIdeas(false)
                      send({ op: 'local', scope, action: { type: 'build_next' } })
                    }}><Route />贴出下一步</button>}
                    {[watching ? '我现在在哪？' : '看看我漏了什么任务', '总被秒，怎么排查？', '换戒指要看什么？'].map((q) => (
                      <button key={q} onClick={() => { send('say', q); setIdeas(false) }}>{q}</button>
                    ))}
                    {!s.level && <button onClick={() => { send('answer'); setIdeas(false) }}>直接说</button>}
                  </div>
                )}
              </div>
              <button className="mode-button" title={cloud ? cloudTip : '切换模型'} aria-haspopup="dialog"
                aria-label={cloud ? undefined : '模型设置'} onClick={() => open('model')}>
                {cloud || s.model ? <Brain /> : <Flame />}
                {cloud ? 'DeepSeek · ' + (cloud.context ? '连续' : '单轮') : s.model ? 'Ollama' : '本地引导'}
                <ChevronDown />
              </button>
              {cloud?.context && (attached || s.thinking) && (
                <IconButton label="清空上下文" tip="清空所有对话的模型上下文，保留聊天记录" onClick={() => send('clear_context')}><Eraser /></IconButton>
              )}
            </div>
            <div className="buttons">
              <VoiceInput key={scope} scope={scope} muted={s.muted} draftBusy={!!input.trim()}
                onDraft={draft} onIntent={action => {
                  if (action.type === 'look') return inspect.open()
                  send({ op: 'local', action, scope })
                }} />
              <IconButton className="primary" disabled={!input.trim() || s.thinking} onClick={ask} label="发送"><ArrowUp /></IconButton>
            </div>
          </div>
        </div>
      </div>
      <div className="shortcuts">
        <IconButton label="地图清单" tip="查看全部地图与奖励" onClick={() => open('atlas')}><Map /></IconButton>
        <ProfilePicker s={s} send={send} compact />
        <IconButton label="快速查价" tip="快速查价 · 物品与通货" onClick={() => open('price')}><Coins /></IconButton>
        <IconButton label="回城约定" onClick={() => open('promise')}><NotebookPen />{s.note && <i />}</IconButton>
        {s.level > 0 && <><span className="divider" />
          {s.level < 3 && <button className="text-button" onClick={() => send('more')}>再提示一点</button>}
          <button className="text-button" onClick={() => send('answer')}>直接说</button>
        </>}
      </div>
      {inspect.panel}
      {(!handoff || handoff.scope === scope) && <Suspense>
        {modal === 'builds' && <BuildsPanel scope={scope} close={closeTool} onAdvisor={buildQuestion} />}
        {modal === 'tactics' && <TacticsPanel scope={scope} close={closeTool} material={handoff?.crop}
          onDraft={draft} draftBusy={!!input.trim()} />}
        {modal === 'advisor' && <AdvisorPanel scope={scope} close={closeTool} material={handoff?.material} fromBuild={handoff?.fromBuild}
          initialQuery={handoff?.query} initialQuestion={handoff?.question} select={q => {
            pendingQuestion.current = { text: q, until: Date.now() + 120_000 }
            inspect.open()
          }} settings={() => open('model')} onDraft={draft} draftBusy={!!input.trim()}
          ordinary={handoff?.query === input.trim() ? () => {
            ordinary.current = input
            tell('已回到普通提问，发送时不会联网检索。')
            field.current?.focus()
          } : undefined} />}
      </Suspense>}
    </main>
  )
}

function Inspector({ s }: {s: Session}) {
  return (
    <aside className="right" id="inspector" aria-label="提醒依据与记录">
      <div className="block">
        <h2>
          <Brain />
          提醒依据
        </h2>
        <section className={'verdict ' + (s.waiting ? 'countdown' : '')} aria-live="polite">
          <strong>
            {s.waiting ? <Hourglass /> : <span className="signal" />}
            {s.decision}
            {s.waiting !== null ? ' · ' + s.waiting + ' 秒' : ''}
          </strong>
          <p>{s.reason}</p>
          <MapReason s={s} />
          {s.waiting !== null && <progress max={8} value={8 - s.waiting} />}
        </section>
      </div>
      <div className="block records">
        <details className="activity" open>
          <summary><Clock3 />本局记录 <small>{s.trace.length}</small><ChevronDown /></summary>
          {s.trace.length === 0 ? (
            <p className="empty">{s.sensing.status === 'watching' ? '等待新事件' : '等待第一次报点'}</p>
          ) : (
            <ol>{s.trace.slice().reverse().map((line, i) => (
              <li key={i}><time>{clock(line.at)}</time><span>{line.text}</span></li>
            ))}</ol>
          )}
        </details>
        {s.sensing.recent.length > 0 && (
          <details className="past">
            <summary><History />监听前的记录<ChevronDown /></summary>
            <ol>{s.sensing.recent.map((item, i) => (
              <li key={i}><time title={item.at}>{item.at.slice(11)}</time><span>{item.label}</span></li>
            ))}</ol>
          </details>
        )}
      </div>
    </aside>
  )
}

function UpdateControl({ status, check, install }: {
  status: string
  check: () => void
  install: (version: string) => void
}) {
  const labels: Record<string, string> = {
    checking: '正在检查更新…',
    installing: '正在准备重启…',
    current: '已是最新版',
    offline: '检查更新失败 · 重试',
    failed: '未能安装更新 · 重试',
  }
  const ready = /^\d+\.\d+\.\d+$/.test(status)
  return (
    <span className="update">
      篝火 · {version}
      {!status || status === 'off' ? null : (
        <button
          className={ready ? 'available' : ''}
          disabled={status === 'checking' || status === 'installing'}
          title={ready ? '已通过签名校验。点击查看更新选项' : '从 GitHub 检查新版'}
          onClick={() => ready ? install(status) : check()}
        >
          {ready ? `新版 ${status} 已下载 · 更新并重启` : labels[status] ?? '检查更新'}
        </button>
      )}
    </span>
  )
}

function App() {
  const [s, set] = useState<Session>()
  const [problem, fail] = useState('')
  const [modal, show] = useState<Modal | null>(null)
  useEffect(() => {
    if (s?.tacticsOpen && !document.querySelector('dialog[open]')) show('tactics')
  }, [s?.tacticsOpen])
  const close = () => show(null)
  const [selectedVersion, selectVersion] = useState('')
  const busy = useRef(false)
  const sequence = useRef<Promise<void>>(Promise.resolve())
  function request(type: Action | 'attach' | ChatCommand, value?: string) {
    // Capture the rendered revision now, before a delayed dispatch or poll
    // can switch to another player. An older core still uses legacy marks.
    if (type === 'mark' && s?.campaign.revision) value = s.campaign.revision + ':' + value
    if (s?.chat) {
      if (type === 'say') type = { op: type, text: value ?? '' }
      else if (type === 'hint' || type === 'more' || type === 'answer') type = { op: type }
    }
    sequence.current = sequence.current.then(async () => {
      busy.current = true
      try {
        const result = type === 'attach' ? await attach()
          : typeof type === 'object' ? await chat(s!.chat!.revision, type)
          : await dispatch(type, value)
        set(result)
        fail('')
      } catch (e) {
        fail(String(e))
      } finally {
        busy.current = false
      }
    })
    return sequence.current
  }
  useEffect(() => {
    request('attach')
  }, [])
  useEffect(() => {
    if (!s || problem) return
    const t = setInterval(() => {
      if (!busy.current && !document.hidden) request('state')
    }, 600)
    return () => clearInterval(t)
  }, [!!s, problem])
  if (problem || !s)
    return (
      <div className="connect">
        <img width={60} src="/campfire.svg" />
        <h1>{problem ? '后台已断开' : '正在连接篝火…'}</h1>
        {problem && (
          <>
            <p>{problem}</p>
            <button
              onClick={() => {
                fail('')
                request('attach')
              }}
            >
              <RefreshCcw />
              重新连接
            </button>
          </>
        )}
      </div>
    )
  return (
    <>
      <header className="shell-head">
        <div className="brand"><img src="/campfire.svg" alt="" />篝火<span>Campfire</span></div>
        {s.waiting !== null && <button className="countdown-chip" onClick={() => show('inspector')}>{s.decision} · {s.waiting} 秒</button>}
        {s.waiting === null && !!(s.quietLeft || s.muted) &&
          <button className="countdown-chip" onClick={() => show('settings')}>{s.muted ? '已静音' : '专注中 · ' + clock(s.quietLeft)}</button>}
        <div className="buttons controls">
          {s.chat && !s.chat.empty && <IconButton label="新对话" onClick={() => request({ op: 'new' })}><MessageCirclePlus /></IconButton>}
          <IconButton label="聊天历史" aria-haspopup="dialog" onClick={() => show('history')}><History /></IconButton>
          <IconButton label="设置与工具" aria-haspopup="dialog" onClick={() => show('settings')}><Settings2 /></IconButton>
        </div>
      </header>
      <Conversation key={s.session} s={s} send={request} open={show} modal={modal} close={close} />
      {modal === 'history' && <ChatHistory key={s.chat?.revision} s={s} close={close} change={op => { request(op); close() }} />}
      {modal === 'settings' && <Preferences s={s} send={request} open={show} close={close} />}
      {(modal === 'explorer' || modal === 'promise') &&
        <Dialog title={modal === 'promise' ? '回城约定' : '冒险与地图'} close={close} icon={modal === 'promise' ? <NotebookPen /> : <Map />}>
          <Reports key={s.session} s={s} send={request} open={show} promise={modal === 'promise'} />
        </Dialog>}
      {modal === 'inspector' && <Dialog title="提醒依据与记录" close={close} icon={<ScrollText />}><Inspector s={s} /></Dialog>}
      <div className="update-slot" data-current={!s.update || ['off', 'current'].includes(s.update)}>
        <UpdateControl status={s.update ?? ''} check={() => request('check_update')}
          install={(v) => { selectVersion(v); show('update') }} />
      </div>
      {modal === 'overlay' && <OverlayPanel s={s} send={request} close={close} browse={() => show('atlas')} />}
      {modal === 'atlas' && <Atlas s={s} send={request} close={close} />}
      {modal === 'model' && <ModelSettings s={s} close={close} sync={set} />}
      {modal === 'price' && <PriceDialog close={close} />}
      {modal === 'pins' && <PinsPanel scope={sceneScope(s)} close={close} />}
      {(modal === 'stop' || modal === 'reset' || modal === 'update') && (
        <Dialog title={modal === 'update' ? `更新到 ${selectedVersion}？` : modal === 'stop' ? '退出篝火和后台？' : '开始新一局？'} close={close}>
          <p>
            {modal === 'update' && '更新会重启篝火。'}
            将清空本局的约定、对话与报点记录。地图档案中的勾选会保留。
            {modal === 'stop' ? '仅关闭窗口可以保留本局。' : modal === 'reset' ? '其他工作台会同步重置。' : ''}
          </p>
          <div className="buttons">
            <button onClick={close}>{modal === 'update' ? '稍后再说' : '取消'}</button>
            <button className="primary"
              disabled={modal === 'update' && s.update !== selectedVersion}
              onClick={() => {
                if (modal === 'update') request('install_update', selectedVersion)
                else request(modal)
                close()
              }}
            >
              {modal === 'update' ? '更新并重启' : modal === 'stop' ? '完全退出' : '开始新一局'}
            </button>
          </div>
        </Dialog>
      )}
    </>
  )
}
createRoot(document.getElementById('root')!).render(priceWindow ? <PricePopup /> : <App />)
