import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { AudioLines, Check, Download, Mic, MicOff, Pause, Pin, Trash2 } from 'lucide-react'
import { Dialog, IconButton } from '../../Controls'
import './voice.css'

type Wake = 'campfire' | 'pine'
type LocalAction =
  | { type: 'map_todo' }
  | { type: 'pin'; side?: 'left' | 'right'; count?: 1 | 2 | 3 }
  | { type: 'hide_pins'; target: 'last' | 'all' }
  | { type: 'memo'; text: string }
type Intent = LocalAction | { type: 'read_item' } | { type: 'look' }
type Props = {
  scope: string
  onDraft: (text: string) => void
  onIntent?: (intent: Intent) => void
  draftBusy?: boolean
  muted?: boolean
}
type Phase = 'off' | 'installing' | 'loading' | 'paused' | 'waiting' | 'listening' | 'decoding' | 'ready' | 'error'
type Status = {
  phase: Phase
  hint: string
  id: number
  enabled: boolean
  installed: boolean
  wake: Wake
  commands: boolean
  draft?: string
  intent?: LocalAction
}
type Control =
  | { type: 'status' | 'review' | 'stop' | 'install' }
  | { type: 'start'; wake: Wake; commands: boolean }
  | { type: 'discard'; id: number }
const labels: Record<Phase, string> = {
  off:'未开启', installing:'安装中', loading:'模型加载中', paused:'已暂停', waiting:'待唤醒',
  listening:'正在收音', decoding:'正在听写', ready:'口述待核对', error:'语音不可用',
}
function useVoice(scope: string, review: boolean) {
  const [status, set] = useState<Status>()
  const [error, warn] = useState('')
  const [busy, lock] = useState(false)
  const generation = useRef(0)
  const active = useRef(false)
  async function send(control: Control) {
    const background = control.type === 'review' || control.type === 'status'
    if (active.current && background) return
    const stamp = ++generation.current
    active.current = true
    if (!background) lock(true)
    try {
      const next = await invoke<Status>('voice_control', { scope, control })
      if (stamp !== generation.current) return
      set(next)
      if (!background || next.phase !== 'error') warn('')
      return next
    } catch {
      if (stamp === generation.current) warn('语音后台未响应。可用托盘菜单关闭语音输入。')
    } finally {
      if (stamp === generation.current) { lock(false); active.current = false }
    }
  }
  useEffect(() => {
    const poll = () => void send({ type: review ? 'review' : 'status' })
    poll()
    const tid = window.setInterval(poll, review ? 850 : 1600)
    return () => { clearInterval(tid); generation.current++; active.current = false }
  }, [scope, review])
  return { status, error, busy, send }
}

export function VoiceInput(props: Props) {
  const [open, show] = useState(false)
  const { status: s } = useVoice(props.scope, false)
  const label = s ? labels[s.phase] : '未开启'
  return <>
    <IconButton className={'voice-launch ' + (s?.phase ?? '')} label="语音输入"
      tip={'语音输入 · ' + label} aria-haspopup="dialog" onClick={() => show(true)}>
      {s?.phase === 'ready' ? <AudioLines/> : s?.phase === 'paused' ? <Pause/> : <Mic/>}
    </IconButton>
    {open && <VoicePanel key={props.scope} {...props} close={() => show(false)} />}
  </>
}

function suggestion(s: Status, text: string): { title: string; action: Intent } | undefined {
  if (s.draft !== text) return
  if (s.intent) {
    if (s.intent.type === 'map_todo') return { title: '查看本图待办', action: s.intent }
    const title = s.intent.type === 'pin' ? '确认贴屏' : s.intent.type === 'memo' ? '贴为临时便签' : '确认收起'
    return { title, action: s.intent }
  }
  if (/^(?:帮我)?(?:看|看看)(?:一下)?刚复制的装备$/.test(text)) {
    return { title: '检查主动复制的装备', action: { type: 'read_item' } }
  }
  if (text === '帮我看看' || text === '看一下屏幕') return { title: '选择查看区域', action: { type: 'look' } }
}

export function VoicePanel({ scope, close, onDraft, onIntent, draftBusy, muted }: Props & { close: () => void }) {
  const { status: s, busy, error, send } = useVoice(scope, true)
  const [wake, changeWake] = useState<Wake>('campfire')
  const [commands, changeCommands] = useState(false)
  const [text, changeText] = useState('')
  const previous = useRef(0)
  useEffect(() => {
    if (!s) return
    if (s.enabled) { changeWake(s.wake); changeCommands(s.commands) }
    if (previous.current !== s.id) {
      changeText(s.draft ?? '')
      previous.current = s.id
    }
  }, [s])
  const plan = s && onIntent && suggestion(s, text)
  const invalid = !text.trim() || /sk-[a-z0-9_-]{8,}/i.test(text)
  const fixed = busy || s?.enabled || s?.phase === 'installing'
  const label = wake === 'pine' ? '你好小松' : '篝火'
  async function finish(kind: 'discard' | 'chat' | 'action') {
    if (!s?.id || busy || (kind !== 'discard' && invalid)) return
    const result = await send({ type: 'discard', id: s.id })
    if (!result || result.phase === 'error' || result.id) return
    if (kind === 'chat') { onDraft(text.trim()); close() }
    if (kind === 'action' && plan && onIntent) { onIntent(plan.action); close() }
  }
  return <Dialog title="语音输入" icon={<Mic/>} close={close}>
    <div className="voice-panel">
      <section className={'voice-phase ' + (s?.phase ?? '')} role="status">
        <AudioLines/>
        <div><strong>{s ? labels[s.phase] : '正在连接语音后台'}</strong>
          <p>{s?.phase === 'ready' ? '已暂停收音，请核对文字。' : s?.hint}</p></div>
      </section>
      {error && <p className="warning" role="alert">{error}</p>}
      {s?.id && s.draft ? <>
        <label className="voice-review">刚才听到
          <textarea value={text} rows={3} maxLength={300} onChange={e => changeText(e.target.value)} />
        </label>
        <p>草稿在本机保留两分钟。填入后再按发送才会提问。</p>
        {draftBusy && <p className="warning">输入框已有内容，请先处理原草稿。</p>}
        {invalid && !!text.trim() && <p className="warning">请移除疑似密钥后再试。</p>}
        <div className="buttons">
          <button disabled={busy} onClick={() => void finish('discard')}><Trash2/>丢弃</button>
          {plan && <button disabled={busy || invalid} onClick={() => void finish('action')}><Pin/>{plan.title}</button>}
          <button className="primary" disabled={busy || invalid || draftBusy} onClick={() => void finish('chat')}>
            <Check/>填入提问
          </button>
        </div>
      </> : <>
        <div className="voice-options">
          <span>唤醒词</span>
          <div className="buttons">
            <button disabled={fixed} aria-pressed={wake === 'campfire'} onClick={() => changeWake('campfire')}>篝火</button>
            <button disabled={fixed} aria-pressed={wake === 'pine'} onClick={() => changeWake('pine')}>你好小松</button>
          </div>
        </div>
        <div>
          <label className="voice-check">
            <input type="checkbox" disabled={fixed} checked={commands} onChange={e => changeCommands(e.target.checked)}/>
            允许语音控制贴屏
          </label>
          <p>{commands ? '连着说「' + label + '，这张图还有什么没做」「' + label + '，贴到右边」或「' + label + '，收起来」。只做本地贴屏，不改进度。'
            : '默认只留可编辑草稿。勾选后可直接贴本图待办、最近回答和临时便签，也可收起。'}</p>
        </div>
        <p>仅在游戏前台用默认麦克风。本地识别，不保存或上传录音。切出暂停，关工作台后仍在托盘运行。</p>
        <details><summary>怎么提问和记便签</summary>
          <p>说「{label}，这张图还漏了什么」。开启贴屏控制后，也可说「{label}，帮我记一下，回城换戒指」。单独唤醒后 7 秒内说下一句只会留草稿。</p>
          <p>外放或邻座可能误唤醒，同屋建议选不同唤醒词。可随时从托盘关闭语音输入。</p>
        </details>
      </>}
      {s && !s.enabled && (!s.installed || s.phase === 'error') && <div className="voice-pack">
        <strong>离线语音包 · 约 181 MB</strong>
        <p>从 GitHub 下载 k2-fsa 的 SenseVoiceSmall 量化模型与 sherpa-onnx，自动校验。预留 550 MB，安装完成后不会自动开麦。</p>
        <details>
          <summary>离线安装</summary>
          <p>将已校验的 voice-pack 文件夹放在 campfire-core.exe 同一目录。检查通过后点开启。</p>
        </details>
      </div>}
      {muted && <p className="warning">请先解除篝火静音。</p>}
      <div className="buttons voice-controls">
        {s && !s.enabled && (!s.installed || s.phase === 'error') &&
          <button className={s.installed ? '' : 'primary'} disabled={busy || s.phase === 'installing'} onClick={() => void send({ type:'install' })}>
            <Download/>{s.phase === 'installing' ? '安装中…' : s.installed ? '重新安装' : '下载并校验 · 181 MB'}
          </button>}
        {s?.enabled
          ? <button disabled={busy} onClick={() => void send({ type:'stop' })}><MicOff/>停止收音</button>
          : s?.installed && <button className="primary" disabled={busy || muted || s.phase === 'installing'}
            onClick={() => void send({ type:'start', wake, commands })}><Mic/>开启语音输入</button>}
      </div>
    </div>
  </Dialog>
}
