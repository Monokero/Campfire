import { useEffect, useLayoutEffect, useRef, useState, type ClipboardEvent, type PointerEvent } from 'react'
import { createPortal } from 'react-dom'
import { Check, Eye, EyeOff, ImagePlus, Pin, SlidersHorizontal, Trash2, X } from 'lucide-react'
import { Dialog, IconButton } from '../../Controls'
import {
  confirmation, defaults, errorText, looksLikeKey, pinRequest, position, preview, showPin, sideText, stageImage,
  type PinCommand, type PinItem, type PinPayload, type PinState, type PinStyle,
} from './api'
import { decodePin } from './image'
import './pins.css'

export { closePins, showPin, stageImage, type PinPayload, type PinState, type Side } from './api'

// A selection is accepted only from this message, never another chat or a
// neighboring input. Keyboard focus and pointer selection both remain usable.
function selected(source: Element | null, text: string) {
  const selection = window.getSelection()
  if (!selection?.rangeCount || selection.isCollapsed || !source ||
      !source.contains(selection.anchorNode) || !source.contains(selection.focusNode)) return text
  const snippet = selection.toString().trim()
  return snippet && text.includes(snippet) ? snippet : text
}

type ActionProps = PinPayload & { scope: string; label?: string }

export function PinAction(props: ActionProps) {
  return <QuickPin key={props.scope} {...props} />
}

function QuickPin(props: ActionProps) {
  const [busy, setBusy] = useState(false)
  const [result, report] = useState<{ message: string; dialog: Element | null }>()
  useEffect(() => {
    if (!result) return
    const id = window.setTimeout(() => report(undefined), 3200)
    return () => clearTimeout(id)
  }, [result])
  return <>
    <IconButton
      label={props.label ?? ('text' in props ? '贴到右侧' : '将图片贴到右侧')}
      tip={'text' in props ? '贴到右侧 · 可先选中一段文字' : '将图片贴到右侧'}
      className="pins-quick" disabled={busy || !props.scope}
      onMouseDown={(e) => e.preventDefault()}
      onClick={async (e) => {
        const source = e.currentTarget.closest('[data-pin-source], .message, .saved, article')
        const dialog = e.currentTarget.closest('dialog')
        const payload = 'text' in props ? { text: selected(source, props.text) } : { image: props.image }
        setBusy(true)
        try {
          await showPin(payload, 'right', props.scope)
          report({ message: confirmation(defaults), dialog })
        } catch (err) {
          report({ message: errorText(err), dialog })
        } finally { setBusy(false) }
      }}
    >{result?.message.startsWith('已贴') ? <Check /> : <Pin />}</IconButton>
    {result && createPortal(
      <div className="pins-feedback" role="status">{result.message}</div>,
      result.dialog ?? document.body,
    )}
  </>
}

function Picture({ image }: { image: ImageData }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useLayoutEffect(() => {
    canvas.current?.getContext('2d')?.putImageData(image, 0, 0)
  }, [image])
  return <canvas ref={canvas} width={image.width} height={image.height} role="img" aria-label="贴图预览" />
}

type OptionsProps = { style: PinStyle; change: (value: PinStyle) => void }

function Range({ style, change }: OptionsProps) {
  return <select aria-label="显示范围" value={style.desktop ? 'desktop' : 'game'}
    onChange={(e) => {
      const desktop = e.target.value === 'desktop'
      change({ ...style, desktop, y: style.automatic ? (desktop ? 28 : defaults.y) : style.y })
    }}>
    <option value="game">仅游戏内</option>
    <option value="desktop">桌面也显示</option>
  </select>
}

function Adjustments({ style, change, image, text }: OptionsProps & { image?: ImageData; text?: string }) {
  const x = style.x ?? (style.side === 'left' ? 0 : 100)
  const move = (x: number, y: number) => change({
    ...style, automatic: undefined, x: x === 0 || x === 100 ? undefined : x, side: x < 50 ? 'left' : 'right', y,
  })
  const drag = useRef({ x: 0, y: 0 })
  const sample = useRef<HTMLDivElement>(null)
  function place(e: PointerEvent<HTMLDivElement>) {
    const host = e.currentTarget
    const card = sample.current
    if (!card) return
    const area = host.getBoundingClientRect()
    const fit = (n: number, size: number, fallback: number) =>
      size <= 0 ? fallback : Math.min(100, Math.max(0, Math.round(n / size * 100)))
    move(
      fit(e.clientX - area.left - host.clientLeft - drag.current.x, host.clientWidth - card.offsetWidth, x),
      fit(e.clientY - area.top - host.clientTop - drag.current.y, host.clientHeight - card.offsetHeight, style.y),
    )
  }
  return <div className="pins-adjustments">
    <div className="pins-sample" aria-label="贴屏位置预览" role="group"
      onPointerDown={(e) => {
        if (!e.isPrimary || e.button !== 0 || !sample.current) return
        const rect = sample.current.getBoundingClientRect()
        const inside = sample.current.contains(e.target as Node)
        drag.current = inside ? { x: e.clientX - rect.left, y: e.clientY - rect.top }
          : { x: rect.width / 2, y: rect.height / 2 }
        e.currentTarget.setPointerCapture(e.pointerId)
        place(e)
      }}
      onPointerMove={(e) => { if (e.currentTarget.hasPointerCapture(e.pointerId)) place(e) }}>
      <div ref={sample} style={{
        left: x + '%', top: style.y + '%', transform: 'translate(-' + x + '%, -' + style.y + '%)',
        opacity: style.opacity / 100, width: Math.round(1.34 * style.scale) + 'px',
        fontSize: Math.round(10.5 * style.scale / 100) + 'px',
      }}>
        {image ? <Picture image={image} /> : <span>{text?.trim() || '贴屏预览'}</span>}
      </div>
    </div>
    <div className="pins-tools">
      <div className="pins-switch" role="group" aria-label="贴屏方向">
        {(['left', 'right'] as const).map((side) => <button key={side} type="button"
          onClick={() => move(side === 'left' ? 0 : 100, style.y)} aria-pressed={style.x == null && style.side === side}>{sideText(side)}</button>)}
      </div>
      <select aria-label="保留时长" value={style.minutes}
        onChange={(e) => change({ ...style, minutes: Number(e.target.value) })}>
        {[1, 5, 15, 60, 0].map((m) => <option key={m} value={m}>
          {m ? m + ' 分钟' : '本局保留'}
        </option>)}
      </select>
    </div>
    {([
      ['x', '水平位置', 0, 100],
      ['y', '垂直位置', 0, 100],
      ['scale', '缩放', 70, 160],
      ['opacity', '不透明度', 35, 100],
    ] as const).map(([key, label, min, max]) => <label key={key}>
      {label}<input aria-label={label} type="range" value={style[key] ?? x} min={min} max={max}
        onChange={(e) => key === 'x' ? move(Number(e.target.value), style.y)
          : key === 'y' ? move(x, Number(e.target.value))
          : change({ ...style, [key]: Number(e.target.value) })} />
      <output>{style[key] ?? x}%</output>
    </label>)}
    <small>可拖动预览，贴条会避开清单。切档、新对话或退出时清空。</small>
  </div>
}

function status(item: PinItem) {
  switch (item.visibility) {
    case 'hidden': return '已收起'
    case 'failed': return '显示失败，请缩小或重试'
    case 'crowded': return '放不下，请换一侧或缩小'
    case 'waiting': return item.style.desktop ? '准备显示' : '回到游戏可见'
    default: return item.style.desktop ? '桌面也显示' : '仅游戏内'
  }
}

function SavedPin({ scope, item, busy, send }: {
  scope: string; item: PinItem; busy: boolean; send: (op: PinCommand, note?: string) => Promise<boolean>
}) {
  const [image, setImage] = useState<ImageData>()
  const [edit, setEdit] = useState<PinStyle>()
  const hidden = item.visibility === 'hidden'
  const { id } = item
  useEffect(() => {
    if (item.text != null) return
    let active = true
    preview(scope, id).then((data) => { if (active) setImage(data) }).catch(() => {})
    return () => { active = false }
  }, [scope, id, item.text])

  return <li>
    <div className="pins-tools">
      {image && <div className="pins-thumb"><Picture image={image} /></div>}
      <div className="pins-summary">
        <strong title={item.text ?? undefined}>{item.text ?? '图片'}</strong>
        <small>
          {position(item.style)} · {status(item)}
          {' · '}{item.remaining == null ? '本局' : Math.ceil(item.remaining / 60) + ' 分钟'}
          {item.shortened && ' · 已省略长文'}
        </small>
      </div>
      <div className="pins-tools pins-row-actions">
        <IconButton label="调整贴条" disabled={busy} aria-expanded={!!edit}
          onClick={() => setEdit(edit ? undefined : item.style)}><SlidersHorizontal /></IconButton>
        <IconButton label={hidden ? '重新展开' : '收起贴条'} disabled={busy}
          onClick={() => send({ type: 'toggle', id, hidden: !hidden })}>{hidden ? <Eye /> : <EyeOff />}</IconButton>
        <IconButton label="删除贴条" disabled={busy}
          onClick={() => send({ type: 'delete', id })}><Trash2 /></IconButton>
      </div>
    </div>
    {item.text && (item.shortened || item.text.length > 38 || item.text.includes('\n')) &&
      <details className="pins-full"><summary>查看全文</summary><div>{item.text}</div></details>}
    {edit && <div className="pins-editor">
      <Adjustments style={edit} change={setEdit} image={image} text={item.text ?? ''} />
      <div className="pins-tools">
        <Range style={edit} change={setEdit} />
        <button type="button" className="text-button" disabled={busy} onClick={() => setEdit(undefined)}>取消</button>
        <button type="button" className="primary" disabled={busy} onClick={async () => {
          if (await send({ type: 'edit', id, style: edit }, hidden ? '已保存，贴条仍收起' : confirmation(edit))) {
            setEdit(undefined)
          }
        }}>应用</button>
      </div>
    </div>}
  </li>
}

type PanelProps = { scope: string; close: () => void }
export function PinsPanel(props: PanelProps) {
  // Closing or moving to a new scope also drops drafts and pending previews.
  return <Desk key={props.scope} {...props} />
}

function Desk({ scope, close }: PanelProps) {
  const [state, setState] = useState<PinState>()
  const [style, change] = useState(defaults)
  const [adjust, setAdjust] = useState(false)
  const [text, setText] = useState('')
  const [image, setImage] = useState<ImageData>()
  const [reading, setReading] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, fail] = useState('')
  const [notice, report] = useState('')
  const [offline, disconnect] = useState('')
  const file = useRef<HTMLInputElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  const alive = useRef(false)
  const revision = useRef(0)
  const pending = useRef(false)
  const load = useRef(0)

  useEffect(() => {
    alive.current = true
    input.current?.focus()
    let active = true
    let fetching = false
    async function refresh() {
      if (pending.current || fetching || document.hidden) return
      fetching = true
      const version = revision.current
      try {
        const pins = await pinRequest(scope, { type: 'list' })
        if (active && version === revision.current) { setState(pins); disconnect('') }
      } catch (e) {
        if (active && version === revision.current) { setState(undefined); disconnect(errorText(e)) }
      } finally { fetching = false }
    }
    refresh()
    const timer = window.setInterval(refresh, 1200)
    return () => { active = false; alive.current = false; clearInterval(timer) }
  }, [scope])
  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => report(''), 3500)
    return () => clearTimeout(timer)
  }, [notice])

  async function send(op: PinCommand | (() => Promise<PinCommand>), result = '') {
    if (pending.current) return false
    pending.current = true
    revision.current++
    setBusy(true)
    fail('')
    report('')
    try {
      const request = typeof op === 'function' ? await op() : op
      if (!alive.current) return false
      const pins = await pinRequest(scope, request)
      if (!alive.current) return false
      setState(pins)
      disconnect('')
      report(result)
      return true
    } catch (e) {
      fail(errorText(e))
      return false
    } finally {
      setBusy(false)
      pending.current = false
    }
  }

  async function choose(blob: File) {
    if (pending.current) return
    const n = ++load.current
    setReading(true)
    fail('')
    try {
      const decoded = await decodePin(blob)
      if (alive.current && n === load.current) setImage(decoded)
    } catch (e) {
      if (alive.current && n === load.current) fail(errorText(e))
    } finally { if (n === load.current) setReading(false) }
  }

  function inputText(value: string) {
    if (looksLikeKey(value)) {
      fail('含疑似密钥，已拦截。')
      return
    }
    setText(value)
    fail('')
  }

  function paste(e: ClipboardEvent<HTMLDivElement>) {
    // Only a user-initiated paste into this open dialog, never a global read.
    if (e.clipboardData.files.length) {
      e.preventDefault()
      choose(e.clipboardData.files[0])
    } else if (e.target !== input.current && !pending.current) {
      const value = e.clipboardData.getData('text/plain')
      if (value && !image && !text) {
        e.preventDefault()
        inputText(value)
        input.current?.focus()
      }
    }
  }

  const add = async () => {
    const box = input.current
    const value = box && box.selectionEnd > box.selectionStart
      ? text.slice(box.selectionStart, box.selectionEnd) : text
    const ok = await send(async () => ({
      type: 'show', style,
      payload: image ? { image: await stageImage(scope, image) } : { text: value.trim() },
    }), confirmation(style))
    if (!ok) return
    if (image) setImage(undefined)
    else setText('')
    change(defaults)
    setAdjust(false)
  }

  return <Dialog title="图文贴屏" icon={<Pin />} close={close}>
    <div className="pins-panel" onPaste={paste}>
      <div className="pins-compose">
        {image ? <div className="pins-draft">
          <Picture image={image} />
          <IconButton label="移除图片" disabled={busy} onClick={() => setImage(undefined)}><X /></IconButton>
        </div> : <textarea
          ref={input} autoFocus rows={3} aria-label="贴屏文字" value={text} disabled={busy}
          placeholder="写下备忘，或按 Ctrl + V 粘贴文字、图片"
          onChange={(e) => inputText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && e.ctrlKey && !e.nativeEvent.isComposing && text.trim() && !reading) {
              e.preventDefault()
              add()
            }
          }}
        />}
        <input type="file" hidden ref={file} aria-label="选择本机图片" accept="image/png,image/jpeg,image/webp"
          onChange={(e) => {
            const chosen = e.currentTarget.files?.[0]
            e.currentTarget.value = ''
            if (chosen) choose(chosen)
          }} />
        {adjust && <Adjustments style={style} change={change} image={image} text={text} />}
        <div className="pins-tools">
          <IconButton label="选择图片" tip="选择图片 · PNG、JPEG 或 WebP"
            disabled={busy || reading} onClick={() => file.current?.click()}><ImagePlus /></IconButton>
          <IconButton label="位置、大小和时长" aria-expanded={adjust}
            onClick={() => setAdjust(!adjust)} disabled={busy}><SlidersHorizontal /></IconButton>
          <Range style={style} change={change} />
          <button type="button" className="primary" disabled={busy || reading || (!image && !text.trim())}
            onMouseDown={(e) => e.preventDefault()} onClick={add}>
            {reading ? '读取中…' : style.x == null ? '贴到' + sideText(style.side) : '贴到这里'}
          </button>
        </div>
      </div>
      {error || offline ? <p className="pins-error" role="alert">{error || offline}</p> :
        <p className={notice ? 'pins-notice' : ''} role="status">
          {notice || (style.desktop
            ? '其他应用前也可见，鼠标会穿透贴条。'
            : '鼠标可穿透。' + (style.minutes ? style.minutes + ' 分钟后移除。' : '本局保留。') + '仅存本机内存。')}
        </p>}
      {!!state?.items.length && <div className="pins-list">
        <div className="pins-tools">
          <strong>本局贴条 · {state.items.length}</strong>
          <button type="button" className="text-button" disabled={busy || state.items.every((p) => p.visibility === 'hidden')}
            onClick={() => send({ type: 'close', target: 'all' }, '已全部收起，可单独展开')}>全部收起</button>
        </div>
        <ul>{state.items.map((item) => <SavedPin key={item.id} {...{ item, scope, busy, send }} />)}</ul>
      </div>}
    </div>
  </Dialog>
}
