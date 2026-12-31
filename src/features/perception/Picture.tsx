import { useLayoutEffect, useRef, useState, type PointerEvent } from 'react'
import { Crop, Pin, RotateCcw } from 'lucide-react'
import { IconButton } from '../../Controls'
import { showPin, stageImage } from '../pins/api'
import { errorText } from './api'
import { stageAdvisorCrop, type Material as AdvisorMaterial } from '../advisor/api'
import type { Ticket as TacticsCrop } from '../tactics/crop'

type Point = { x: number; y: number }
type Bounds = Point & { width: number; height: number }
const bounds = (a: Point, b: Point): Bounds => ({
  x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(a.x - b.x), height: Math.abs(a.y - b.y),
})

export function Picture({ image, scope, until, report, fail, advisor, tactics }: {
  advisor?: (material: AdvisorMaterial) => void
  tactics?: (ticket: TacticsCrop) => void
  image: ImageData; scope: string; until: number
  report: (text: string) => void; fail: (text: string) => void
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const start = useRef<Point | null>(null)
  const [drag, setDrag] = useState<Bounds>()
  const [crop, setCrop] = useState<Bounds>()
  const [busy, setBusy] = useState(false)
  const alive = useRef(false)
  useLayoutEffect(() => {
    alive.current = true
    const node = canvas.current!
    node.width = image.width
    node.getContext('2d')?.putImageData(image, 0, 0)
    return () => { alive.current = false; node.width = 0 }
  }, [image])
  const full = { x: 0, y: 0, width: image.width, height: image.height }
  const area = drag ?? crop ?? full
  function point(e: PointerEvent<HTMLCanvasElement>): Point {
    const rect = e.currentTarget.getBoundingClientRect()
    const clamp = (n: number, size: number) => Math.max(0, Math.min(size, Math.round(n * size)))
    return {
      x: clamp((e.clientX - rect.left) / rect.width, image.width),
      y: clamp((e.clientY - rect.top) / rect.height, image.height),
    }
  }
  function stop() { start.current = null; setDrag(undefined) }
  async function pin() {
    if (busy || start.current || Date.now() >= until) return
    setBusy(true)
    try {
      const pixels = crop
        ? canvas.current!.getContext('2d')!.getImageData(crop.x, crop.y, crop.width, crop.height)
        : image
      // Issue a fresh single-use pin only for this exact, approved crop.
      const handle = await stageImage(scope, pixels)
      if (!alive.current || Date.now() >= until) return
      await showPin({ image: handle }, 'right', scope)
      if (alive.current) report('已贴到右侧，回到游戏可见。')
    } catch (e) {
      if (alive.current) fail(errorText(e))
    } finally {
      if (alive.current) setBusy(false)
    }
  }
  const partial = crop && (crop.width < image.width || crop.height < image.height)
  async function transfer(destination: 'tactics' | 'advisor') {
    if (!partial || busy || drag || !alive.current || !canvas.current || Date.now() >= until) return
    setBusy(true)
    try {
      const pixels = canvas.current.getContext('2d')!.getImageData(crop.x, crop.y, crop.width, crop.height)
      if (destination === 'tactics' && tactics) {
        // This is a local visual reference. No binary data leaves this webview.
        const { stageTacticsCrop } = await import('../tactics/crop')
        if (!alive.current) return
        const ticket = await stageTacticsCrop(scope, pixels, until)
        if (alive.current) tactics(ticket)
      } else if (destination === 'advisor' && advisor) {
        const material = await stageAdvisorCrop(scope, pixels, until)
        if (alive.current) advisor(material)
      }
    } catch (e) {
      if (alive.current) fail(errorText(e))
    } finally {
      if (alive.current) setBusy(false)
    }
  }
  return <div className="perception-picture">
    <div className="perception-frame">
      <div>
        <canvas ref={canvas} width={image.width} height={image.height} role="img" aria-label="截图预览"
          onPointerDown={e => {
            if (!e.isPrimary || e.button !== 0 || busy) return
            e.currentTarget.setPointerCapture(e.pointerId)
            start.current = point(e)
          }}
          onPointerMove={e => {
            if (start.current && e.currentTarget.hasPointerCapture(e.pointerId)) setDrag(bounds(start.current, point(e)))
          }}
          onLostPointerCapture={stop} onPointerCancel={stop}
          onPointerUp={e => {
            if (!start.current || !e.currentTarget.hasPointerCapture(e.pointerId)) return
            const picked = bounds(start.current, point(e))
            if (picked.width >= 4 && picked.height >= 4) setCrop(picked)
            else fail('选区太小，请拖出一个矩形。')
            stop()
          }} />
        {(crop || drag) && <span aria-hidden style={{
          left: area.x / image.width * 100 + '%', top: area.y / image.height * 100 + '%',
          width: area.width / image.width * 100 + '%', height: area.height / image.height * 100 + '%',
        }} />}
      </div>
    </div>
    <div className="perception-actions">
      <small><Crop size={14} />{crop || drag ? '选区' : '整张'} {area.width} × {area.height}</small>
      {crop && <IconButton label="恢复整张" disabled={busy} onClick={() => setCrop(undefined)}><RotateCcw /></IconButton>}
      <button className="primary" disabled={busy || !!drag} onClick={pin}>
        <Pin />{crop ? '贴出选区' : '贴出整张'}
      </button>
    </div>
    {partial && <div className="perception-actions">
      {tactics && <button disabled={busy || !!drag} onClick={() => transfer('tactics')}>战术对照 · 本机</button>}
      {advisor && <button disabled={busy || !!drag} onClick={() => transfer('advisor')}>用裁图问顾问</button>}
    </div>}
    <small>拖动框选局部。贴屏和战术对照只在本机，问顾问需预览后确认发送。</small>
  </div>
}
