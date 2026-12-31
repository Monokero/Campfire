import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ClipboardEvent as PasteEvent } from 'react'
import { createPortal } from 'react-dom'
import { ClipboardPaste, ImagePlus, Scan, Scissors, Trash2 } from 'lucide-react'
import { Dialog, IconButton } from '../../Controls'
import { parseItem } from '../../price'
import { showPin } from '../pins/api'
import { decodePin } from '../pins/image'
import { Comparison, emptyDeck, remove, selectedCard, type Deck } from './Comparison'
import { defaults, describe, equipment, localized, question, summary, type Card } from './equipment'
import { Picture } from './Picture'
import { stageAdvisorRows, type Material as AdvisorMaterial } from '../advisor/api'
import type { Ticket as TacticsCrop } from '../tactics/crop'
import {
  errorText, lifetime, noItem, pastePayload, request, snipFallback, snipTip,
  type Payload, type Signal, type Status,
} from './api'
import './perception.css'

export type { Signal as PerceptionSignal } from './api'
export { request as perceptionRequest } from './api'

type Handlers = {
  onAdvisor?: (ticket: AdvisorMaterial) => void
  onTactics?: (ticket: TacticsCrop) => void
  scope: string
  signal?: Signal | null
  onDraft: (text: string) => void
  hasDraft?: boolean
  onIntent?: (intent: { type: 'look' } | { type: 'read_item' }) => void
  onSelection?: (lines: string[]) => void
}

export function usePerception(props: Handlers) {
  const { scope, signal } = props
  const [modal, show] = useState<{ scope: string; payload?: Payload }>()
  const [picked, save] = useState<{ scope: string; lines: string[] }>()
  const [seen, mark] = useState<{ scope: string; id: number }>()
  const select = useCallback((lines: string[]) => {
    save({ scope, lines })
    props.onSelection?.(lines)
  }, [scope, props.onSelection])
  const open = () => show({ scope })
  const fresh = signal?.source === 'item' && !(seen?.scope === scope && seen.id === signal.id)
  useLayoutEffect(() => { show(undefined); save(undefined); mark(undefined) }, [scope])
  return {
    open,
    selection: !fresh && picked?.scope === scope ? picked.lines : [],
    paste(e: PasteEvent) {
      const payload = pastePayload(e.clipboardData, false)
      if (!payload) return
      e.preventDefault()
      show({ scope, payload })
    },
    button: <IconButton label="截图与装备" aria-haspopup="dialog"
      tip={fresh ? '已收到新装备，点击查看' : '截图与装备 · 可直接粘贴'}
      className={'perception-open' + (fresh ? ' has-item' : '')}
      onClick={open}><Scan /></IconButton>,
    panel: createPortal(<PerceptionPanel {...props} visible={modal?.scope === scope}
      payload={modal?.scope === scope ? modal.payload : undefined}
      consumed={() => show(old => old?.scope === scope ? { scope } : old)}
      onSeen={id => mark({ scope, id })} onSelection={select} close={() => show(undefined)} />, document.body),
  }
}

type Props = Handlers & {
  close: () => void
  visible?: boolean
  payload?: Payload
  consumed?: () => void
  onSeen?: (id: number) => void
}
export function PerceptionPanel(props: Props) {
  return <Review key={props.scope} {...props} />
}

type Photo = { image: ImageData; until: number }

function Review({ scope, signal, visible = true, payload, consumed, onSeen, onDraft, onSelection, hasDraft, close, onAdvisor, onTactics }: Props) {
  const [status, sync] = useState<Status>()
  const [deck, setDeck] = useState<Deck>(emptyDeck)
  const [photo, setPhoto] = useState<Photo>()
  const [display, displayAs] = useState<'items' | 'image' | 'empty'>('empty')
  const [rows, choose] = useState<string[]>([])
  const [busy, wait] = useState(false)
  const [error, setError] = useState('')
  const [note, setNote] = useState('')
  const [clock, tick] = useState(Date.now)
  const file = useRef<HTMLInputElement>(null)
  const panel = useRef<HTMLDivElement>(null)
  const version = useRef(0)
  const seen = useRef(0)
  const queue = useRef(Promise.resolve())
  const selectionPending = useRef(false)
  const candidate = selectedCard(deck)
  const cards = deck.worn ? [deck.worn, ...deck.candidates] : deck.candidates
  const pair = [deck.worn, candidate].filter((s): s is Card => !!s)
  const hasCards = cards.length > 0
  const shown = display === 'items' && hasCards
  const picture = display === 'image' ? photo : undefined
  const oldest = Math.min(...cards.map(c => c.until), photo?.until ?? Infinity)
  const deadline = picture?.until ?? (shown ? Math.min(...pair.map(c => c.until)) : Infinity)
  const seconds = Math.max(0, Math.ceil((deadline - clock) / 1000))

  // Keep user decisions ordered across native IPC, including rapid select /
  // unselect and a close while decoding. Scope changes unmount all local data.
  function send(op: Parameters<typeof request>[1]) {
    const call = queue.current.then(() => request(scope, op))
    queue.current = call.then(() => undefined, () => undefined)
    return call
  }
  function report(text: string) { setError(''); setNote(text) }
  function fail(text: string) { setNote(''); setError(text) }
  function unselect(remote = true) {
    choose([])
    onSelection?.([])
    if (remote && (rows.length || selectionPending.current)) void send({ type: 'select', leases: [], rows: [] }).catch(() => {})
  }
  function resetLocal() {
    version.current++
    wait(false)
    unselect(false)
    setDeck(emptyDeck)
    setPhoto(undefined)
    displayAs('empty')
  }
  async function clear() {
    resetLocal()
    if (signal) seen.current = signal.id
    try { await send({ type: 'clear' }); report('已清空本次材料。') }
    catch (e) { fail(errorText(e)) }
  }
  function discard(id: number) {
    const next = remove(deck, id)
    change(next)
    void send({ type: 'discard', id }).catch(e => fail(errorText(e)))
  }
  function change(next: Deck) {
    version.current++
    wait(false)
    unselect()
    setDeck(next)
    displayAs('items')
    report('')
  }
  async function toggle(type: 'shortcut' | 'quick', enabled: boolean) {
    if (!enabled) resetLocal()
    wait(true)
    try {
      const reply = await send({ type, enabled })
      sync(reply)
      report(enabled ? '' : '已关闭并清空材料。')
    } catch (e) { fail(errorText(e)) }
    finally { wait(false) }
  }

  function begin() {
    const id = ++version.current
    wait(true)
    unselect()
    setPhoto(undefined)
    displayAs('empty')
    report('')
    return id
  }

  async function load(payload: Payload | { kind: 'receipt'; id: number }) {
    const id = begin()
    const start = Date.now()
    try {
      if (payload.kind === 'error' || payload.kind === 'image') {
        void send({ type: 'forget' }).catch(() => {})
      }
      if (payload.kind === 'error') throw new Error(payload.message)
      if (payload.kind === 'image') {
        const image = await decodePin(payload.file)
        if (id !== version.current || Date.now() >= start + lifetime) return
        setPhoto({ image, until: start + lifetime })
        displayAs('image')
        tick(Date.now())
        return
      }
      const reply = payload.kind === 'receipt'
        ? await send({ type: 'claim', id: payload.id })
        : await send({ type: 'manual', summary: summary(payload.material), rows: defaults(payload.material) })
      if (id !== version.current) return
      const added = payload.kind === 'item' && reply.lease
        ? [{ ...payload.material, id: reply.lease, until: start + Math.min(lifetime, reply.remainingMs) }]
        : (reply.receipts ?? []).map(r => ({
            ...equipment(parseItem(localized(r.item))), defaults: r.defaults, id: r.id, until: start + Math.min(lifetime, r.remainingMs),
          }))
      const card = added.at(-1)
      if (!card || !(card.until > Date.now()) || (payload.kind === 'receipt' && card.id !== payload.id)) throw new Error(noItem)
      const others = [...deck.candidates, ...added].filter(c => c.until > Date.now())
      while (others.length > 3) {
        const oldest = others.shift()!
        void send({ type: 'discard', id: oldest.id }).catch(() => {})
        report('最多同时比较 3 件候选，已移除最早的一件。')
      }
      setDeck({
        worn: deck.worn && deck.worn.until > Date.now() ? deck.worn : undefined,
        candidates: others, chosen: card.id,
      })
      displayAs('items')
      tick(Date.now())
    } catch (e) {
      if (id === version.current) fail(errorText(e))
      if (payload.kind === 'receipt') void send({ type: 'discard', id: payload.id }).catch(() => {})
    } finally { if (id === version.current) wait(false) }
  }

  function incoming(event: Signal) {
    if (event.id <= seen.current) return
    seen.current = event.id
    onSeen?.(event.id)
    if (event.source === 'item') {
      void load({ kind: 'receipt', id: event.id })
      return
    }
    begin()
    wait(false)
    if (event.source === 'snip') report(snipTip)
    else fail(event.source === 'rejected' ? noItem : snipFallback)
  }

  async function snip() {
    const id = begin()
    try {
      const reply = await send({ type: 'look' })
      if (id !== version.current) return
      seen.current = reply.signal?.id ?? seen.current
      report(snipTip)
    } catch (e) { if (id === version.current) fail(errorText(e)) }
    finally { if (id === version.current) wait(false) }
  }

  useLayoutEffect(() => () => { version.current++ }, [])
  useLayoutEffect(() => {
    if (visible) panel.current?.focus({ preventScroll: true })
  }, [visible])
  useEffect(() => {
    if (!visible) return
    let active = true
    const before = version.current
    void send({ type: 'status' }).then(reply => {
      if (!active) return
      sync(reply)
      if (before === version.current && reply.signal) incoming(reply.signal)
    }).catch(e => { if (active && version.current === before) fail(errorText(e)) })
    return () => { active = false }
  }, [visible])
  useEffect(() => {
    if (!visible) return
    if (payload) {
      if (signal) seen.current = signal.id
      void load(payload)
      consumed?.()
    } else if (signal) incoming(signal)
  }, [visible, payload, signal?.id])

  useEffect(() => {
    const dialog = panel.current?.closest('dialog')
    if (!visible || !dialog) return
    function paste(e: ClipboardEvent) {
      if (!e.clipboardData) return
      e.preventDefault()
      const next = pastePayload(e.clipboardData, true)
      if (next) void load(next)
    }
    dialog.addEventListener('paste', paste)
    return () => dialog.removeEventListener('paste', paste)
  })

  useEffect(() => {
    if (!Number.isFinite(oldest)) return
    function expire() {
      const now = Date.now()
      tick(now)
      if (now < oldest) return
      let next = deck
      for (const card of cards) if (card.until <= now) next = remove(next, card.id)
      setDeck(next)
      if (photo && photo.until <= now) setPhoto(undefined)
      if (deadline <= now) {
        unselect(false)
        displayAs('empty')
        report('本次材料已过期，请重新粘贴。')
      }
    }
    const timer = window.setTimeout(expire, Math.max(1, Math.min(visible ? 1000 : lifetime, oldest - Date.now())))
    window.addEventListener('focus', expire)
    return () => { clearTimeout(timer); window.removeEventListener('focus', expire) }
  }, [oldest, clock, visible, deck, photo, deadline])

  async function select(lines: string[]) {
    if (Date.now() >= deadline) return
    const id = version.current
    selectionPending.current = true
    wait(true)
    try {
      await send({ type: 'select', leases: pair.map(s => s.id), rows: lines })
      if (id === version.current && Date.now() < deadline) { choose(lines); onSelection?.(lines); report('') }
    } catch (e) {
      if (id === version.current) { unselect(false); fail(errorText(e)) }
    } finally {
      selectionPending.current = false
      if (id === version.current) wait(false)
    }
  }
  function ask(lines: string[]) {
    if (hasDraft || Date.now() >= deadline) return
    try {
      onDraft(question(deck.worn, candidate, lines))
      close()
    } catch (e) { fail(errorText(e)) }
  }
  async function pin(lines: string[]) {
    if (Date.now() >= deadline) return
    wait(true)
    try {
      await showPin({ text: describe(deck.worn, candidate, lines) }, 'right', scope)
      report('已贴到右侧，回到游戏可见。')
    } catch (e) { fail(errorText(e)) }
    finally { wait(false) }
  }

  if (!visible) return null
  const advisor = onAdvisor && ((material: AdvisorMaterial) => {
    if (material.until <= Date.now()) return
    close()
    onAdvisor(material)
  })
  const tactics = onTactics && ((crop: TacticsCrop) => {
    if (crop.until <= Date.now()) return
    close()
    onTactics(crop)
  })
  return <Dialog title="截图与装备" icon={<Scan />} close={close}
    headerAction={(photo || hasCards) && <IconButton label="清空全部材料" onClick={clear}><Trash2 /></IconButton>}>
    <div className="perception" ref={panel} tabIndex={-1}>
      {picture && <Picture key={picture.until} image={picture.image} until={picture.until} scope={scope}
        report={report} fail={fail} advisor={advisor} tactics={tactics} />}
      {shown && <Comparison key={candidate?.id} {...{ deck, change, discard, hasDraft, busy, select, pin }}
        selected={rows} asking={ask} />}
      {shown && advisor && rows.length>0 && <button type="button" disabled={busy} onClick={async()=>{
        const before=version.current
        wait(true)
        try {
          const ticket=await stageAdvisorRows(scope,deck.worn,candidate,rows)
          if (before===version.current && panel.current) advisor(ticket)
        } catch(e) { if (before===version.current) fail(errorText(e)) }
        finally{if (before===version.current) wait(false)}
      }}>用所选属性问顾问</button>}
      {!picture && !shown && <div className="perception-empty">
        <ClipboardPaste size={28} />
        <strong><kbd>Ctrl</kbd> + <kbd>V</kbd> 粘贴一件装备或一张截图</strong>
        <small>也可以直接粘贴到聊天输入框。</small>
      </div>}
      {error && <p role="alert" className="warning">{error}</p>}
      {note && <p role="status">{note}</p>}
      {!shown && hasCards && <button className="text-button" onClick={() => { displayAs('items'); report('') }}>
        查看已有装备（{cards.length}）
      </button>}
      <div className="perception-actions perception-import">
        <button type="button" disabled={busy || status?.available === false} onClick={snip}><Scissors />
          {picture ? '重新截图' : '系统框选'}</button>
        <button type="button" disabled={busy} onClick={() => file.current?.click()}><ImagePlus />选择图片</button>
        <input hidden type="file" ref={file} accept="image/png,image/jpeg,image/webp"
          onChange={e => {
            const selected = e.currentTarget.files?.[0]
            e.currentTarget.value = ''
            if (selected) void load({ kind: 'image', file: selected })
          }} />
      </div>
      {Number.isFinite(deadline) &&
        <small className="perception-timer">本机暂存 · {seconds} 秒后过期{shown && ' · 设为现穿不延长时间'}</small>}
      {status?.available === false ? <small>当前仅支持手动导入。可用 Win+Shift+S 截图后粘贴。</small> :
        <details className="perception-options" open={!shown && !picture}>
          <summary>游戏快捷键{status?.quick && ' · 已开启快速交付'}</summary>
          <div className="perception-settings">
          <div className="row">
            <span>游戏中按 <kbd>Alt</kbd> + <kbd>Q</kbd> 框选截图</span>
            <button type="button" className="switch" role="switch" aria-label="游戏中启用 Alt+Q" aria-checked={!!status?.shortcut}
              disabled={busy || !status} onClick={() => toggle('shortcut', !status?.shortcut)} />
          </div>
          {status?.shortcut && <>
            <div className="row">
              <span>本局复制后按 <kbd>Alt</kbd> + <kbd>Q</kbd> 交付装备</span>
              <button type="button" className="switch" role="switch" aria-label="本局快速交付装备" aria-checked={status.quick}
                disabled={busy} onClick={() => toggle('quick', !status.quick)} />
            </div>
            <small>{status.quick
              ? '游戏中 Ctrl+C 或 Ctrl+Alt+C 后 8 秒内按 Alt+Q，只读取这一次。其余时间仍是截图。'
              : '开启后，在游戏里复制装备，8 秒内按 Alt+Q 才读取。'}</small>
          </>}
          </div>
        </details>}
      {!Number.isFinite(deadline) && <small>仅在本机保留 120 秒。切档、换对话或关闭快捷交付会清空。</small>}
    </div>
  </Dialog>
}
