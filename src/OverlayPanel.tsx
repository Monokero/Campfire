import { useState } from 'react'
import { Check, ListChecks, LockKeyhole, Map, Pin, Play, Square } from 'lucide-react'
import { Dialog } from './Controls'
import { oldCoreHint, type Action, type Session } from './api'
import { ProfilePicker } from './ProfilePicker'

type Overlay = NonNullable<Session['overlay']>
const choices = [
  ['recommended', '推荐'],
  ['optional', '可选'],
  ['exploration', '探索'],
] as const

function describe(overlay: Overlay, log: Session['sensing']) {
  switch (overlay.reason) {
    case 'ready':
      return `本图有 ${overlay.pending} 项待办${overlay.filtered ? `，另有 ${overlay.filtered} 项已筛除` : ''}。切回游戏即可看到浮窗。`
    case 'undo':
      return '浮窗里的目标已勾完，5 秒内可以撤销。'
    case 'filtered':
      return `还有 ${overlay.filtered} 项待办未选入浮窗。可在上方调整分类。`
    case 'town':
      return '城镇里自动隐藏。进入有待办的地图，回到游戏窗口就会显示。'
    case 'empty':
      return '本图目标已完成或跳过。需要重查时，在全部地图里改回「待核对」。'
    case 'unlisted':
      return '本图暂无单列待办。手册里的路线或触发条件可在全部地图中查看。'
    case 'quiet':
      if (log.restored) return '这张图暂无特别需要留意的内容。启动时不补发进图提示。'
      return '这张图暂无特别需要留意的内容。只在进图时短暂提示，随后自动收起。'
    case 'restricted':
      return '本图的目标只适用于其他剧情阶段，当前区域不显示。可在全部地图里查看条件。'
    case 'unrecognized':
      return '区域名称和编号未能匹配已收录的剧情地图。进入有待办的地图后显示。'
    case 'loading':
      return '正在切换区域，进入新地图后会重新核对。'
    case 'paused':
      return '日志监听已暂停。恢复监听并重新进图后显示。'
    case 'identity':
      if (log.historical) return '已核对本次登录的进图记录。点下方档案确认本人后即可恢复本图清单。'
      return '等待确认本局角色。点击下方档案，确认后按本图进度显示。'
    case 'unavailable':
      return '浮窗启动失败，请完全退出篝火后重试。'
    case 'off':
      return '已关闭自动显示，仍可查看全部地图。'
    case 'waiting':
      if (log.status === 'missing' || log.status === 'unavailable')
        return '暂时无法读取游戏日志，恢复后会自动重试。'
      if (log.manual) return '手动报点时不显示浮窗，等待游戏记录下一次进图。'
      if (log.historical) return '这次进图早于本轮监听。请在游戏里重新进入有待办的地图。'
      return '等待游戏日志确认当前地图。有待办时自动显示。'
  }
}

type Props = {
  s: Session
  send: (action: Action, value?: string) => Promise<void>
  close: () => void
  browse: () => void
}

export function OverlayPanel({ s, send, close, browse }: Props) {
  const o = s.overlay
  const log = s.sensing
  const place = log.manual || log.loading ? '' : log.area
  const priorities = o?.priorities
  const running = o?.demo === 'on'
  const pending = o?.demo === 'starting' || o?.demo === 'stopping'
  const [sending, setSending] = useState(false)
  async function toggle(action: 'overlay_demo' | 'overlay', on: boolean) {
    setSending(true)
    try { await send(action, on ? 'on' : 'off') }
    finally { setSending(false) }
  }
  return (
    <Dialog title="置顶清单" icon={<Pin />} close={close}>
      <div className="row overlay-option">
        <div>
          <strong>在游戏中自动显示</strong>
          <p>游戏在前台时显示待办。已收录但没有单列待办的野外地图只短暂提示。</p>
        </div>
        <button
          role="switch"
          aria-label="自动显示置顶清单"
          aria-checked={!!o?.enabled}
          className="switch"
          disabled={!o || sending}
          onClick={() => toggle('overlay', !o?.enabled)}
        />
      </div>
      {priorities && (
        <div className="overlay-levels" role="group" aria-label="浮窗显示类别">
          <div className="row">
            <strong>浮窗显示类别</strong>
            <span className="subtle">不影响完整清单</span>
          </div>
          <div className="overlay-choices">
            <span title="永久奖励始终列入浮窗"><LockKeyhole />必拿</span>
            {choices.map(([key, title]) => {
              const checked = priorities[key]
              return (
                <button
                  key={key}
                  aria-pressed={checked}
                  data-priority={title}
                  onClick={() => send('overlay_priority', key + (checked ? ':off' : ':on'))}
                >
                  {checked && <Check />}{title}
                </button>
              )
            })}
          </div>
        </div>
      )}
      <section className="overlay-status" aria-live="polite">
        <ListChecks />
        <div>
          {place && <strong>{log.restored ? '本次登录 · 清单已恢复 · ' : log.historical ? '上次记录 · ' : ''}{place}</strong>}
          <div>{o?.priorities ? describe(o, log) : oldCoreHint}</div>
          {o?.enabled && s.campaign.locked && <ProfilePicker s={s} send={send} />}
          {o?.reason === 'paused' &&
            <button className="text-button" onClick={() => send('watch', 'on')}>恢复日志监听</button>}
          {o?.saveError && <p className="warning">设置保存失败，仅本局生效。</p>}
        </div>
      </section>
      <div className="demo-copy" aria-live="polite">
        <strong>{running ? '克斯演示中' : '试用克斯浮窗'}</strong>
        <p>单击标题折叠，拖动标题移动。勾选后 5 秒内可撤销。演示不影响真实进度。</p>
        {o?.demo === 'missing' && <p className="warning">未找到演示程序，请完整解压预览包。</p>}
        {o?.demo === 'failed' && <p className="warning">演示操作失败，请稍后重试。</p>}
      </div>
      <div className="row">
        <button className="text-button" onClick={browse} disabled={!s.campaign.profile}>
          <Map />查看全部地图
        </button>
        <button
          className={running ? '' : 'primary'}
          disabled={!o || pending || sending}
          onClick={() => toggle('overlay_demo', !running)}
        >
          {running ? <Square /> : <Play />}
          {pending ? (o.demo === 'starting' ? '启动中…' : '结束中…') : running ? '结束演示' : '试用浮窗'}
        </button>
      </div>
    </Dialog>
  )
}
