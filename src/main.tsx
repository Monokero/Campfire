import { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { version } from '../package.json'
import {
  ArrowUp,
  BadgeCheck,
  Bell,
  BellOff,
  BookOpen,
  Brain,
  Check,
  ChevronRight,
  CircleHelp,
  Clock3,
  Compass,
  Flame,
  Footprints,
  Gift,
  Hourglass,
  House,
  Map,
  MessageCircle,
  Moon,
  NotebookPen,
  Radio,
  Power,
  RefreshCcw,
  RotateCcw,
  Volume2,
  VolumeX,
  Skull,
  Sparkles,
  Trash2,
  Settings2,
} from 'lucide-react'
import { attach, clock, dispatch, type Action, type Session } from './api'
import Scenery from './Scenery'
import { MapSummary, MapReason } from './Atlas'
import './theme.css'

type Send = (type: Action, value?: string) => void
const locations = { town: '回到城镇', field: '野外探索', unknown: '等你报点' }
const sources = {
  watching: '日志监听中',
  paused: '日志已暂停',
  missing: '未找到日志 · 重试中',
  unavailable: '日志不可读 · 重试中',
  reopening: '正在重连',
  '': '请先退出旧版后台',
}
const topics = { reward: '支线奖励', gear: '装备取舍', death: '阵亡复盘' }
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

function Reports({ s, send }: { s: Session; send: Send }) {
  const [draft, setDraft] = useState('')
  const [editing, edit] = useState(false)
  const { status, lastLevel, events: count } = s.sensing
  const paused = status === 'paused'
  return (
    <aside className="left">
      <div className="block">
        <div className="row">
          <h2>
            <Compass />
            冒险感知
          </h2>
          {status && (
            <button
              className="watch"
              onClick={() => send('watch', paused ? 'on' : 'off')}
              title="只读本机 Client.txt，恢复后从文件末尾继续"
            >
              {paused ? '恢复监听' : '暂停监听'}
            </button>
          )}
        </div>
        <div className="source">
          <div className="row">
            <span className={status === 'watching' ? 'online' : ''}>
              <Radio />
              {sources[status]}
            </span>
            {status === 'watching' && <span>{count} 条新事件</span>}
          </div>
          {lastLevel && <p title="最近一次升级记录，可能属于其他角色">上次升级 · {lastLevel}</p>}
        </div>
        <div className="report-grid">
          {events.map(([cmd, label, Icon]) => (
            <button
              key={cmd}
              aria-pressed={
                (cmd === 'explore' && s.location === 'field') ||
                (cmd === 'town' && s.location === 'town')
              }
              onClick={() => send(cmd)}
            >
              <Icon />
              {label}
            </button>
          ))}
        </div>
        <div className="row subtle">
          <span>同区阵亡 · 近 8 分钟</span>
          <strong>{s.deaths} 次</strong>
        </div>
      </div>
      <MapSummary s={s} send={send} />
      <details className="block fallback" open={s.reward !== 'unsure' || !s.campaign.area}>
        <summary>
          <Gift />
          手动奖励提醒
        </summary>
        <div className="reward-grid">
          {rewardOptions.map(([key, label, cmd]) => (
            <button key={key} aria-pressed={key === s.reward} onClick={() => send(cmd)}>
              {label}
            </button>
          ))}
        </div>
        <p className="subtle">
          {s.reward === 'pending'
            ? '已记下，回城时再核对。'
            : s.reward === 'unsure'
              ? '确认没领后才会主动提醒。'
              : s.reward === 'done'
                ? '已划掉，不再提醒。'
                : '已经跳过，随时可以改。'}
        </p>
      </details>
      <div className="block">
        <h2>
          <NotebookPen />
          回城约定
        </h2>
        {!s.note || editing ? (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              if (draft.trim()) {
                send('note', draft)
                setDraft('')
                edit(false)
              }
            }}
          >
            <textarea
              value={draft}
              maxLength={80}
              aria-label="回城约定"
              placeholder="比如，整理仓库里的戒指"
              rows={2}
              onChange={(e) => setDraft(e.target.value)}
            />
            <div className="buttons">
              <button type="submit" className="save" disabled={!draft.trim()}>
                <Check />
                记下约定
              </button>
              {editing && (
                <button
                  type="button"
                  onClick={() => {
                    edit(false)
                    setDraft('')
                  }}
                >
                  取消
                </button>
              )}
            </div>
          </form>
        ) : (
          <div className="saved">
            <p>{s.note}</p>
            <div className="row">
              <button
                onClick={() => {
                  setDraft(s.note)
                  edit(true)
                }}
              >
                修改
              </button>
              <button aria-label="取消约定" onClick={() => send('note', '')}>
                <Trash2 />
                取消约定
              </button>
            </div>
          </div>
        )}
      </div>
    </aside>
  )
}

function Conversation({ s, send }: { s: Session; send: Send }) {
  const [input, setInput] = useState('')
  const [modelName, editModel] = useState<string | null>(null)
  const feed = useRef<HTMLDivElement>(null)
  const last = s.history.at(-1)
  useEffect(() => {
    const node = feed.current
    if (node) node.scrollTop = node.scrollHeight
  }, [last?.at, last?.text, s.history.length])
  const ask = () => {
    if (input.trim() && !s.thinking) {
      send('say', input.trim())
      setInput('')
    }
  }
  const fresh = s.history.length === 1
  const log = s.sensing
  const watching = log.status === 'watching'
  const showArea = watching && !log.manual && !!log.area
  const title = showArea
    ? log.area
    : log.loading
      ? '切换区域中'
      : watching && !log.manual
        ? '等待区域记录'
        : locations[s.location]
  const detail = showArea
    ? (log.historical ? '上次记录' : '最近进入') +
      ' · 区域等级 ' +
      log.areaLevel +
      ' · ' +
      log.areaAt.slice(5, 19)
    : log.loading
      ? '正在读图 · 暂停提醒'
      : log.manual || !watching
        ? '手动报点 · ' + sources[log.status]
        : '只读 Client.txt · 等待下一次切图'
  return (
    <main>
      <div className="banner">
        <Scenery town={s.location === 'town'} />
        <div className="scene-info">
          <span>
            <i />
            {s.game}
          </span>
          <h1 title={title}>{title}</h1>
          <small title={log.historical ? '启动前的记录仅供参考，不触发提醒' : detail}>{detail}</small>
        </div>
      </div>
      <div className="row chat-title">
        <h2>
          <MessageCircle />
          篝火对话
        </h2>
        <span className="tag">
          <BookOpen />
          {topics[s.topic]}
          {s.level > 0 ? ' · ' + ['', '第一条线索', '进一步提示', '直接解答'][s.level] : ''}
        </span>
      </div>
      <div className="chat" ref={feed} role="log" aria-label="篝火对话">
        {s.history.map((m, i) => (
          <article className={m.kind} key={i}>
            {m.kind !== 'user' && (
              <div className="avatar">{m.kind === 'alert' ? <Bell /> : <Flame />}</div>
            )}
            <div className="message">
              <div className="who">
                {m.kind === 'user' ? '我' : m.kind === 'alert' ? '回城提醒' : '篝火'}{' '}
                <time>{clock(m.at)}</time>
              </div>
              <p>{m.text}</p>
            </div>
          </article>
        ))}
        {s.thinking && <p className="subtle">本机模型正在思考…</p>}
        {fresh && (
          <div className="ideas">
            {[
              watching ? '我现在在哪？' : '看看我漏了什么任务',
              '总被秒，怎么排查？',
              '换戒指要看什么？',
            ].map((q, i) => (
              <button key={q} onClick={() => send('say', q)}>
                {[<CircleHelp />, <Skull />, <BadgeCheck />][i]}
                {q}
                <ChevronRight />
              </button>
            ))}
          </div>
        )}
      </div>
      <div className="composer">
        <div className="buttons prompts">
          <button onClick={() => send('hint')}>
            <Sparkles />
            帮我看看
          </button>
          <button onClick={() => send('more')} disabled={s.level === 0 || s.level === 3}>
            再提示一点
          </button>
          <button onClick={() => send('answer')}>直接说</button>
        </div>
        <div className="entry">
          <textarea
            rows={2}
            value={input}
            maxLength={320}
            aria-label="和篝火说话"
            onChange={(e) => setInput(e.target.value)}
            placeholder="聊聊支线、阵亡、换装，或说「回城提醒我…」"
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault()
                ask()
              }
            }}
          />
          <div className="row">
            <button className="model" onClick={() => editModel(s.model)} title="配置本机 Ollama 模型">
              <Settings2 />
              {s.model ? 'Ollama · 自由问答' : '本地引导 · 可接入 Ollama'}
            </button>
            <button
              className="primary square"
              disabled={!input.trim() || s.thinking}
              onClick={ask}
              aria-label="发送"
            >
              <ArrowUp />
            </button>
          </div>
        </div>
      </div>
      {modelName !== null && (
        <div
          className="shade"
          onKeyDown={(e) => {
            if (e.key === 'Escape') editModel(null)
          }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) editModel(null)
          }}
        >
          <div role="dialog" aria-modal="true" aria-labelledby="modeltitle">
            <h2 id="modeltitle">自由问答 · 本机 Ollama</h2>
            <p>
              已安装 Ollama 时，可填写运行中的本地模型名。自由提问会把最近 6 条对话和阵亡次数发往本机
              11434 端口。请只用本地模型。报点和提醒依然由规则处理。
            </p>
            <input
              aria-label="本地模型名"
              autoFocus
              maxLength={80}
              placeholder="填写 ollama list 显示的本地模型名"
              value={modelName}
              onChange={(e) => editModel(e.target.value)}
            />
            <div className="buttons">
              <button onClick={() => editModel(null)}>取消</button>
              <button
                onClick={() => {
                  send('model', '')
                  editModel(null)
                }}
              >
                本地引导
              </button>
              <button
                className="primary"
                disabled={!modelName.trim() || /cloud/i.test(modelName)}
                onClick={() => {
                  send('model', modelName.trim())
                  editModel(null)
                }}
              >
                使用模型
              </button>
            </div>
          </div>
        </div>
      )}
    </main>
  )
}

function Inspector({ s, send }: { s: Session; send: Send }) {
  return (
    <aside className="right">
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
        <button className="pause" onClick={() => send(s.quietLeft ? 'resume' : 'quiet')}>
          {s.quietLeft ? (
            <>
              <Bell />
              恢复提醒 · {clock(s.quietLeft)}
            </>
          ) : (
            <>
              <Moon />
              自己试试 · 15 分钟
            </>
          )}
        </button>
      </div>
      {s.sensing.recent.length > 0 && (
        <div className="block past">
          <h2>
            <BookOpen />
            监听前的记录
          </h2>
          <ol>
            {s.sensing.recent.map((p, i) => (
              <li key={i}>
                <time title={p.at}>{p.at.slice(11)}</time>
                <span>{p.label}</span>
              </li>
            ))}
          </ol>
        </div>
      )}
      <div className="block activity">
        <h2>
          <Clock3 />
          本局记录
        </h2>
        {s.trace.length === 0 ? (
          <div className="empty">
            {s.sensing.status === 'watching' ? (
              <>
                <p>等待新事件</p>
                <p>下次切换区域时会自动记下。监听前的记录只供参考，不会触发提醒。</p>
              </>
            ) : (
              <>
                <p>等待第一次报点</p>
                <p>试试「还没领」→「我回城了」，等 8 秒看看会发生什么。</p>
              </>
            )}
          </div>
        ) : (
          <ol>
            {s.trace
              .slice()
              .reverse()
              .map((log, i) => (
                <li key={i}>
                  <time>{clock(log.at)}</time>
                  <span>{log.text}</span>
                </li>
              ))}
          </ol>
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
  const [confirm, show] = useState<'reset' | 'stop' | 'update' | null>(null)
  const [selectedVersion, selectVersion] = useState('')
  const busy = useRef(false)
  const sequence = useRef<Promise<void>>(Promise.resolve())
  function request(type: Action | 'attach', value?: string) {
    sequence.current = sequence.current.then(async () => {
      busy.current = true
      try {
        const result = type === 'attach' ? await attach() : await dispatch(type, value)
        set(result)
        fail('')
      } catch (e) {
        fail(String(e))
      } finally {
        busy.current = false
      }
    })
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
  useEffect(() => {
    function close(e: KeyboardEvent) {
      if (e.key === 'Escape') show(null)
    }
    window.addEventListener('keydown', close)
    return () => window.removeEventListener('keydown', close)
  }, [])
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
      <header>
        <div className="brand">
          <img src="/campfire.svg" alt="" />
          篝火<span>Campfire</span>
        </div>
        <div className="live">
          <i />
          后台在线
        </div>
        <time>本局 {clock(s.elapsed)}</time>
        <div className="buttons controls">
          <button
            onClick={() => request('voice', s.voice ? 'off' : 'on')}
            aria-pressed={s.voice}
            title="朗读回城提醒，关闭窗口后仍可朗读"
          >
            {s.voice ? <Volume2 /> : <VolumeX />}
            {s.voice ? '朗读开启' : '朗读关闭'}
          </button>
          <button onClick={() => request(s.muted ? 'unmute' : 'mute')}>
            {s.muted ? <BellOff /> : <Bell />}
            {s.muted ? '已静音' : '提醒开启'}
          </button>
          <button onClick={() => show('reset')}>
            <RotateCcw />
            新一局
          </button>
          <button
            className="square"
            title="退出工作台与后台"
            aria-label="退出工作台与后台"
            onClick={() => show('stop')}
          >
            <Power />
          </button>
        </div>
      </header>
      <div className="panes" key={s.session}>
        <Reports s={s} send={request} />
        <Conversation s={s} send={request} />
        <Inspector s={s} send={request} />
      </div>
      <footer>
        <UpdateControl
          status={s.update ?? ''}
          check={() => request('check_update')}
          install={(v) => { selectVersion(v); show('update') }}
        />
        <span>关窗后仍在系统托盘运行　·　左键打开，右键管理</span>
      </footer>
      {confirm && (
        <div
          className="shade"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) show(null)
          }}
        >
          <div role="dialog" aria-modal="true" aria-labelledby="question">
            <h2 id="question">{confirm === 'update' ? `更新到 ${selectedVersion}？` : confirm === 'stop' ? '退出篝火和后台？' : '开始新一局？'}</h2>
            <p>
              {confirm === 'update' && '更新会重启篝火，游戏不受影响。'}
              将清空本局的约定、对话与报点记录。地图档案中的勾选会保留。
              {confirm === 'stop' ? '仅关闭窗口可以保留本局。' : confirm === 'reset' ? '其他打开的工作台会同步重置。' : ''}
            </p>
            <div className="buttons">
              <button autoFocus onClick={() => show(null)}>
                {confirm === 'update' ? '稍后再说' : '取消'}
              </button>
              <button
                className="primary"
                disabled={confirm === 'update' && s.update !== selectedVersion}
                onClick={() => {
                  if (confirm === 'update') request('install_update', selectedVersion)
                  else request(confirm)
                  show(null)
                }}
              >
                {confirm === 'update' ? '更新并重启' : confirm === 'stop' ? '完全退出' : '开始新一局'}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
