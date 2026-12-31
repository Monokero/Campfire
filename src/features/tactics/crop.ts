import { request } from './api'

export type Crop = { pixels: ImageData; until: number }
export type Ticket = { kind: 'crop'; ticket: string; until: number }

let lease: (Crop & { id: string; scope: string; scene: number; handoff: number }) | undefined
let generation = 0

// No second copy retained by the sender here. Transfer one explicitly
// selected crop to the next mounted panel, never through the daemon.
export async function stageTacticsCrop(scope: string, pixels: ImageData, until: number): Promise<Ticket> {
  const serial = ++generation
  lease = undefined
  const now = Date.now()
  if (!Number.isFinite(until) || until <= now || !(pixels instanceof ImageData)
      || !pixels.data.length || pixels.width > 1600 || pixels.height > 1600
      || pixels.width * pixels.height > 1_440_000) {
    throw new Error('请重新选择一张有效的小图。')
  }
  const deadline = Math.min(until, now + 120_000)
  const { scene, context } = await request(scope, { type: 'status' })
  if (serial !== generation || Date.now() >= deadline || context === 'loading') {
    throw new Error('裁图或场次已失效。')
  }
  const ticket = crypto.getRandomValues(new Uint32Array(4)).join('-')
  const handoff = Math.min(deadline, Date.now() + 5000)
  lease = { id: ticket, pixels, scope, scene, handoff, until: deadline }
  setTimeout(() => {
    if (lease?.id === ticket) lease = undefined
  }, handoff - Date.now())
  return { kind: 'crop', ticket, until: deadline }
}

export function takeTacticsCrop(scope: string, scene: number, token: Ticket): Crop | undefined {
  const current = lease
  if (!current || current.id !== token.ticket) return
  lease = undefined
  if (current.scope !== scope || current.scene !== scene || token.until !== current.until
      || Date.now() >= current.handoff) return
  return { pixels: current.pixels, until: current.until }
}
