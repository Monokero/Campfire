import { useEffect, useRef, useState } from 'react'
import { Bell, Check, ChevronRight, Copy, Flame, History, MessageCirclePlus, Search, X } from 'lucide-react'
import { Dialog, IconButton } from './Controls'
import { chat, clock, sceneScope, type ChatCommand, type ChatHit, type Session } from './api'
import { PinAction } from './features/pins'

type Browse = { s: Session; change: (operation: ChatCommand) => void; close: () => void }

// Search the daemon's bounded in-memory chats on demand. An old or slow result
// must not enter another character's dialog, overwrite live state or trigger a prompt.
export function ChatHistory({ s, change, close }: Browse) {
  const [query, search] = useState('')
  const [hits, show] = useState<ChatHit[]>()
  const [error, fail] = useState(false)
  const revision = s.chat?.revision
  const last = s.history.at(-1)
  // The native dialog moves focus to its first control on showModal().
  const searchField = useRef<HTMLInputElement>(null)
  useEffect(() => { searchField.current?.focus() }, [])
  useEffect(() => {
    if (revision === undefined) return
    let disposed = false
    const timer = setTimeout(async () => {
      try {
        const data = (await chat(revision, { op: 'find', text: query })).chat
        if (!disposed && data?.revision === revision && data.results) {
          show(data.results)
          fail(false)
        }
      } catch { if (!disposed) fail(true) }
    }, query ? 150 : 0)
    return () => { disposed = true; clearTimeout(timer) }
  }, [revision, query, s.history.length, last?.at, last?.text])
  return (
    <Dialog title="聊天历史" icon={<History />} close={close} headerAction={s.chat && !s.chat.empty &&
      <IconButton label="新对话" onClick={() => change({ op: 'new' })}><MessageCirclePlus /></IconButton>}>
      {!s.chat ? <p>请从托盘完全退出旧版篝火，打开新版后使用聊天历史。</p> :
      <div className="chat-archive">
        <div className="search-chats">
          <Search />
          <input ref={searchField} aria-label="搜索聊天" placeholder="搜索本局的问题和回答" value={query} maxLength={120}
            onChange={e => { search(e.target.value); show(undefined) }} />
          {query && <IconButton label="清空搜索" onClick={() => { search(''); show(undefined) }}><X /></IconButton>}
        </div>
        <div className="chat-hits" aria-live="polite">
          {error ? <p>暂时无法读取聊天，请重新打开。</p> :
           !hits ? <p>正在查找…</p> : !hits.length ? <p>{query.trim() ? '没有找到相关对话。' : '本局还没有对话。'}</p> :
            hits.map(hit => (
              <button key={hit.id} onClick={() => {
                if (hit.id === s.chat?.active) close()
                else change({ op: 'open', id: hit.id })
              }}>
                <span className="hit-info">
                  <span className="hit-title">{hit.title}</span>
                  <small>{hit.id === s.chat?.active && <b>当前</b>}{hit.preview}</small>
                </span>
                <time>{clock(hit.at)}</time><ChevronRight />
              </button>
            ))}
        </div>
        <p>点开可继续聊。本局保留最近 12 段，每段最多 60 条。切换角色、开新一局或完全退出后清空。</p>
      </div>}
    </Dialog>
  )
}

function CopyAnswer({ text }: {text: string}) {
  const [state, status] = useState<'idle' | 'done' | 'error'>('idle')
  useEffect(() => {
    if (state === 'idle') return
    const timer = setTimeout(() => status('idle'), 2500)
    return () => clearTimeout(timer)
  }, [state])
  return (
    <span className="copy-answer">
      <IconButton label="复制消息" tip={state === 'done' ? '已复制' : '复制消息'} onClick={async () => {
        try {
          await navigator.clipboard.writeText(text)
          status('done')
        } catch { status('error') }
      }}>{state === 'done' ? <Check /> : <Copy />}</IconButton>
      {state === 'error' && <small role="status">复制失败，请选中文字后按 Ctrl+C</small>}
    </span>
  )
}

export function Messages({ s }: { s: Session }) {
  const content = useRef<HTMLDivElement>(null)
  const atEnd = useRef(true)
  const last = s.history.at(-1)
  useEffect(() => {
    const node = content.current
    if (node && (atEnd.current || last?.kind === 'user')) {
      atEnd.current = true
      node.scrollTop = node.scrollHeight
    }
  }, [last?.at, last?.text, s.history.length, s.thinking])
  useEffect(() => {
    const node = content.current!
    const resize = new ResizeObserver(() => {
      if (atEnd.current) node.scrollTop = node.scrollHeight
    })
    resize.observe(node)
    return () => resize.disconnect()
  }, [])
  const rows = s.history.filter((m, i) => !(i === 0 && m.kind === 'coach' && m.at === 0 && m.text.startsWith('我在。你先按自己的节奏玩')))
  return (
    <div className="chat" ref={content} role="log" aria-label="篝火对话" tabIndex={0}
      onScroll={e => {
        const node = e.currentTarget
        atEnd.current = node.scrollHeight - node.clientHeight - node.scrollTop <= 8
      }}>
      {rows.map((m, i) => (
        <article className={m.kind} key={m.at + '-' + i + m.text.slice(0, 16)}>
          {m.kind !== 'user' && <div className="avatar">{m.kind === 'alert' ? <Bell /> : <Flame />}</div>}
          <div className="message" data-pin-source>
            <div className="who">
              {m.kind === 'user' ? '我' : m.kind === 'alert' ? '回城提醒' : '篝火'}
              <time>{clock(m.at)}</time>
              <CopyAnswer text={m.text} />
              <PinAction scope={sceneScope(s)} text={m.text} />
            </div>
            <p>{m.text}</p>
          </div>
        </article>
      ))}
      {s.thinking && <p className="subtle">{s.deepseek?.enabled ? 'DeepSeek 正在回答…' : '本机模型正在思考…'}</p>}
    </div>
  )
}
