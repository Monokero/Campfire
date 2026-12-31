// Validate encoded dimensions before asking the browser to allocate a bitmap.
// Supported formats are finite, local rasters. No SVG, remote URL, pasted HTML
// or file path gets parsed as a source.
function dimensions(bytes: DataView): [number, number] | null {
  if (bytes.byteLength < 30) return null
  const u16 = (at: number) => bytes.getUint16(at, true)
  const u24 = (at: number) => u16(at) + bytes.getUint8(at + 2) * 65536
  if (bytes.getUint32(0) === 0x89504e47 && bytes.getUint32(4) === 0x0d0a1a0a &&
      bytes.getUint32(12) === 0x49484452) {
    return [bytes.getUint32(16), bytes.getUint32(20)]
  }
  if (bytes.getUint32(0) === 0x52494646 && bytes.getUint32(8) === 0x57454250) {
    switch (bytes.getUint32(12)) {
      case 0x56503858: return [1 + u24(24), 1 + u24(27)]
      case 0x56503820: return [u16(26) & 0x3fff, u16(28) & 0x3fff]
      case 0x5650384c: return [1 + (u16(21) & 0x3fff), 1 + ((u24(22) >> 6) & 0x3fff)]
    }
  }
  if (bytes.getUint16(0) === 0xffd8) {
    let i = 2
    while (i + 9 <= bytes.byteLength && bytes.getUint8(i) === 0xff) {
      const marker = bytes.getUint8(i + 1)
      if (marker === 0xff) { i++; continue }
      if ([0xc0, 0xc1, 0xc2].includes(marker)) {
        return [bytes.getUint16(i + 7), bytes.getUint16(i + 5)]
      }
      const n = bytes.getUint16(i + 2)
      if (n < 2) break
      i += 2 + n
    }
  }
  return null
}

export async function decodePin(file: File): Promise<ImageData> {
  const badImage = '请选择 PNG、JPEG 或 WebP 图片。'
  const tooLarge = '图片太大，请先裁剪或缩小到 16 MB 以内。'
  if (file.size > 16 * 1024 * 1024) throw tooLarge
  if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type)) throw badImage
  const size = dimensions(new DataView(await file.slice(0, 256 * 1024).arrayBuffer()))
  if (!size || !size[0] || !size[1]) throw badImage
  if (Math.max(...size) > 8192 || size[0] * size[1] > 32_000_000) throw tooLarge
  const image = await createImageBitmap(file).catch(() => { throw badImage })
  try {
    const { width, height } = image
    const scale = Math.min(1, 1600 / Math.max(width, height), Math.sqrt(1_440_000 / (width * height)))
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.floor(width * scale))
    canvas.height = Math.max(1, Math.floor(height * scale))
    const context = canvas.getContext('2d')
    if (!context) throw badImage
    context.imageSmoothingQuality = 'high'
    context.drawImage(image, 0, 0, canvas.width, canvas.height)
    return context.getImageData(0, 0, canvas.width, canvas.height)
  } finally {
    image.close()
  }
}
