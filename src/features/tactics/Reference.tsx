import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { ImagePlus, X } from 'lucide-react'
import { IconButton } from '../../Controls'
import { decodePin } from '../pins/image'

import type { Crop } from './crop'

// Scoped to the mounted encounter. No object URLs, OCR, filesystem paths,
// image-bearing IPC, global paste listeners, uploads or durable storage.
export function useReference() {
  const [crop, set] = useState<Crop>()
  const [issue, problem] = useState('')
  const revision = useRef(0)
  const file = useRef<HTMLInputElement>(null)
  const remove = () => { revision.current++; set(undefined); problem('') }
  useLayoutEffect(() => () => { revision.current++ }, [])
  useEffect(() => {
    if (!crop) return
    const remaining = crop.until - Date.now()
    if (remaining <= 0) { remove(); return }
    const id = setTimeout(remove, remaining)
    return () => clearTimeout(id)
  }, [crop])
  async function read(image?: File) {
    if (!image) return
    remove()
    const ticket = revision.current
    const until = Date.now() + 120_000
    try {
      const pixels = await decodePin(image)
      if (ticket === revision.current && Date.now() < until) set({ pixels, until })
    } catch {
      if (ticket === revision.current) problem('请使用 16 MB 内的 PNG、JPEG 或 WebP 裁图。')
    }
  }
  const button = <>
    <IconButton label="选择一张本地裁图" tip="仅本地目视对照，最长保留两分钟" onClick={() => file.current?.click()}>
      <ImagePlus />
    </IconButton>
    <input ref={file} type="file" accept="image/png,image/jpeg,image/webp" hidden
      onChange={e => { void read(e.currentTarget.files?.[0]); e.currentTarget.value = '' }} />
  </>
  const picture = crop && crop.until > Date.now() && <figure>
    <Raster pixels={crop.pixels}/>
    <figcaption>仅本地对照 · 不识图
      <IconButton label="移除裁图" onClick={remove}><X/></IconButton>
    </figcaption>
  </figure>
  return { button, issue, picture, accept: (crop: Crop) => { remove(); set(crop) } }
}

function Raster({ pixels }: { pixels: ImageData }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useLayoutEffect(() => {
    const node = canvas.current!
    node.width = pixels.width
    node.height = pixels.height
    node.getContext('2d')?.putImageData(pixels, 0, 0)
    return () => { node.width = 0; node.height = 0 }
  }, [pixels])
  return <canvas ref={canvas} aria-label="本局参考图" />
}
