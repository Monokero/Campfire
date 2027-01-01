import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { invoke } from '@tauri-apps/api/core'
import { AudioLines, Check, Download, Mic, MicOff, Pause, Pin, Trash2 } from 'lucide-react'
import { Dialog, IconButton } from '../../Controls'
import './voice.css'
import type { LocalIntent as LocalAction } from '../../api'

type Wake = 'campfire' | 'pine'
type Intent = LocalAction | { type: 'look' }
type Props = {
  scope: string
  onDraft: (text: string) => void
  onIntent?: (intent: Intent) => void
  draftBusy?: boolean
  muted?: boolean
}
type Phase = 'off' | 'installing' | 'loading' | 'paused' | 'waiting' | 'listening' | 'decoding' | 'ready' | 'error'
const resource = { runtime:'运行库', model:'语音模型', pack:'语音包' }
const stage = {
  connecting:'正在连接', downloading:'正在下载', retry:'准备重试', verifying:'正在校验',
  extracting:'正在解压', installing:'正在安装', cancelling:'正在取消',
}
type Progress = {
  stage: keyof typeof stage
  part: keyof typeof resource
  attempt: number
  retryCode?: string
  bytes: number
  total: number
  percent: number
  bps?: number
  etaSeconds?: number
}
type Status = {
  progress?: Progress
  installFailed?: boolean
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
  | { type: 'status' | 'review' | 'stop' | 'install' | 'cancel_install' }
  | { type: 'start'; wake: Wake; commands: boolean }
  | { type: 'revise'; id: number; text: string }
  | { type: 'discard'; id: number }
const labels: Record<Phase, string> = {
  off:'未开启', installing:'安装中', loading:'模型加载中', paused:'已暂停', waiting:'待唤醒',
  listening:'正在收音', decoding:'正在听写', ready:'口述待核对', error:'语音不可用',
}
function statusLabel(s: Status) {
  if (s.phase === 'error') {
    if (s.installFailed) return s.installed ? '重新安装未完成' : '安装未完成'
    if (s.hint.includes('[V-HASH]')) return '语音包校验未通过'
  }
  return labels[s.phase]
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
      warn('')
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
  const label = s ? statusLabel(s) : '未开启'
  return <>
    <IconButton className={'voice-launch ' + (s?.phase ?? '')} label="语音输入"
      tip={'语音输入 · ' + label} aria-haspopup="dialog" onClick={() => show(true)}>
      {s?.phase === 'ready' ? <AudioLines/> : s?.phase === 'paused' ? <Pause/> : <Mic/>}
    </IconButton>
    {open && createPortal(<VoicePanel key={props.scope} {...props} close={() => show(false)} />, document.body)}
  </>
}

function suggestion(s: Status, text: string): { title: string; action: Intent } | undefined {
  if (s.draft !== text) return
  if (s.intent) {
    if (s.intent.type === 'map_todo') return { title: '查看本图待办', action: s.intent }
    if (s.intent.type === 'read_item') return { title: '查看已交付装备', action: s.intent }
    if (s.intent.type === 'build_next') return { title: '贴出构筑下一步', action: s.intent }
    if (s.intent.type === 'build_attributes') return { title: '贴出目标属性', action: s.intent }
    if (s.intent.type === 'pin' && s.intent.count === 3) return { title: '贴出已选三条', action: s.intent }
    const title = s.intent.type === 'pin' ? '确认贴屏' : s.intent.type === 'memo' ? '贴为临时便签' : '确认收起'
    return { title, action: s.intent }
  }
  if (text === '帮我看看' || text === '看一下屏幕') return { title: '选择查看区域', action: { type: 'look' } }
}

function DownloadProgress({p}:{p:Progress}) {
  const rate=p.bps
  const seconds=p.etaSeconds
  const active=p.stage==='downloading'
  const known=p.total>0
  const label=p.stage==='connecting'&&p.attempt>1 ? '正在重连' : stage[p.stage]
  return <section className="voice-download">
    <div className="voice-download-row"><strong>{label} · {resource[p.part]}</strong>
      {known&&<strong>{p.percent}%</strong>}
    </div>
    <progress aria-label="语音包安装进度" max={100} value={known?p.percent:undefined}/>
    <div className="voice-download-row">
      <span>{(p.bytes/1e6).toFixed(1)}{known?' / '+(p.total/1e6).toFixed(1):''} MB</span>
      {active&&rate!==undefined&&<strong>{rate>=1e6?(rate/1e6).toFixed(1)+' MB/s':Math.round(rate/1e3)+' KB/s'}</strong>}
    </div>
    {active&&!!seconds&&<p>下载预计还需 {seconds<60?seconds+' 秒':Math.ceil(seconds/60)+' 分钟'}</p>}
    {p.attempt>1&&<p>第 {p.attempt} 次尝试，最多 3 次。{p.retryCode && '上次中断 ['+p.retryCode+']'}</p>}
    <p>可以关闭窗口。取消后保留已经校验的完整下载。</p>
  </section>
}
export function VoicePanel({ scope, close, onDraft, onIntent, draftBusy, muted }: Props & { close: () => void }) {
  const { status: s, busy, error, send } = useVoice(scope, true)
  const [wake, changeWake] = useState<Wake>('campfire')
  const [commands, changeCommands] = useState(false)
  const [text, changeText] = useState('')
  const previous = useRef(0)
  const wasEnabled = useRef(false)
  const edited = useRef(false)
  useEffect(() => {
    if (!s) return
    if (s.enabled) { changeWake(s.wake); changeCommands(s.commands) }
    else if (wasEnabled.current) changeCommands(false)
    wasEnabled.current = s.enabled
    if (previous.current !== s.id) {
      edited.current = false
      changeText(s.draft ?? '')
      previous.current = s.id
    }
  }, [s])
  const plan = s && onIntent && suggestion(s, text)
  const invalid = !text.trim() || /sk-[a-z0-9_-]{8,}/i.test(text)
  // Re-match only the current ephemeral draft, never confirming an action
  // or touching the chat field. Prevent stale matches during an edit.
  useEffect(() => {
    if (!edited.current || !s?.id || !onIntent || invalid || s.draft === text || s.phase !== 'ready' || busy) return
    const id = s.id
    const timer = window.setTimeout(() => {
      edited.current = false
      void send({type:'revise', id, text})
    }, 250)
    return () => window.clearTimeout(timer)
  }, [text, s?.id, s?.draft, s?.phase, invalid, busy, !!onIntent])
  const fixed = busy || s?.enabled || s?.phase === 'installing'
  const progress = s?.phase==='installing'?s.progress:undefined
  const label = wake === 'pine' ? '你好小松' : '篝火'
  async function finish(kind: 'discard' | 'chat' | 'action') {
    if (!s?.id || busy || (kind !== 'discard' && invalid)) return
    const result = await send({ type: 'discard', id: s.id })
    if (!result || result.phase === 'error' || result.id) return
    if (kind === 'chat') { onDraft(text.trim()); close() }
    if (kind === 'action' && plan && onIntent) { onIntent(plan.action); close() }
  }
  const installError = s?.phase === 'error' && s.installFailed
  return <Dialog title="语音输入" icon={<Mic/>} close={close}>
    <div className="voice-panel">
      <section className={'voice-phase ' + (s?.phase ?? '')} role="status">
        <AudioLines/>
        <div><strong>{s ? statusLabel(s) : '正在连接语音后台'}</strong>
          <p>{s?.phase === 'ready' ? '已暂停收音，请核对文字。' : s?.hint}</p>
          {installError && <p>{s.installed
            ? '可尝试使用原有语音包，开启前会先校验。'
            : '重试会复用已校验的完整下载。'}</p>}
        </div>
      </section>
      {error && <p className="warning" role="alert">{error}</p>}
      {progress ? <>
        <DownloadProgress p={progress}/>
        <div className="buttons voice-controls">
          <button disabled={busy||progress.stage==='cancelling'||progress.stage==='installing'}
            onClick={()=>void send({type:'cancel_install'})}>取消安装</button>
        </div>
      </>:s?.id && s.draft ? <>
        <label className="voice-review">刚才听到
          <textarea value={text} rows={3} maxLength={300} onChange={e => {
            edited.current = true
            changeText(e.target.value)
          }} />
        </label>
        <p>本机暂存两分钟。改字后可确认操作，填入提问后需手动发送。</p>
        {plan?.action.type === 'memo' && <p>先核对便签正文和同音字，确认后才贴。</p>}
        {!plan && onIntent && <p>可改为「看看装备」「贴到右边」或「收起刚才那张」。</p>}
        {draftBusy && <p className="warning">输入框已有内容，请先处理原草稿。</p>}
        {invalid && !!text.trim() && <p className="warning">请移除疑似密钥后再试。</p>}
        <div className="buttons voice-controls">
          <button disabled={busy} onClick={() => void finish('discard')}><Trash2/>丢弃</button>
          {plan && <button disabled={busy || invalid} onClick={() => void finish('action')}><Pin/>{plan.title}</button>}
          <button className="primary" disabled={busy || invalid || draftBusy} onClick={() => void finish('chat')}>
            <Check/>填入提问
          </button>
        </div>
      </> : installError && !s.installed ? null : <>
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
            允许直接贴屏和查看装备
          </label>
          <p>{commands ? '只操作本机贴屏、本档构筑和已交付的装备。语音不会读取剪贴板或改进度，便签要先核对。'
            : '默认只留草稿。勾选后可贴本图待办、构筑目标、最近回答或已选属性，收起贴屏或查看已交付装备。'}</p>
        </div>
        <p>仅在游戏前台用默认麦克风。本地识别，不保存或上传录音。切出暂停，关工作台后仍在托盘运行。</p>
        <details><summary>唤醒和常用说法</summary>
          <p>连着说「{label}，看看装备」「{label}，贴到右边」「{label}，收起刚才那张」或「{label}，这张图还有什么没做」。</p>
          <p>在「截图与装备」开启本局快速交付，Ctrl+C 复制后 8 秒内按 Alt+Q。先查看本件三条属性或手动勾选三条，再说「{label}，把这三条属性留下」。</p>
          <p>先为当前角色选一份 BD 路线，再说「{label}，贴出下一步」或「{label}，把我接下来要追的三个属性贴在右边」。只贴这一阶段填写的目标。</p>
          <p>「{label}，帮我记一下，回城换戒指」会留便签草稿。单独唤醒后 7 秒内说的下一句也只留草稿。</p>
          <p>外放或邻座可能误唤醒，同屋建议选不同唤醒词。可随时从托盘关闭语音输入。</p>
        </details>
      </>}
      {!progress && s && !s.enabled && (!s.installed || s.phase === 'error') && <div className="voice-pack">
        <strong>离线语音包 · 约 181 MB</strong>
          <p>从 GitHub 下载 k2-fsa 的 SenseVoiceSmall 量化模型与 sherpa-onnx，自动校验。预留 550 MB，安装完成后不会自动开麦。</p>
        <details>
          <summary>离线安装</summary>
            <p>把已校验的完整语音包放在 %LOCALAPPDATA%\Campfire\v1\voice-pack。识别后可手动开启。移除前请彻底退出篝火。</p>
            <p>模型来自 FunAudioLLM / FunASR 和阿里通义语音实验室。来源、许可和版本见包内 VOICE.md。</p>
        </details>
      </div>}
      {!progress && muted && <p className="warning">请先解除篝火静音。</p>}
      {!progress && <div className="buttons voice-controls">
        {s && !s.enabled && (!s.installed || s.phase === 'error') &&
          <button className={s.installed ? '' : 'primary'} disabled={busy || s.phase === 'installing'} onClick={() => void send({ type:'install' })}>
            <Download/>{s.phase === 'installing' ? '安装中…' : s.installed ? '重新安装' : s.phase === 'error' ? '重试安装' : '下载并校验 · 181 MB'}
          </button>}
        {s?.enabled
          ? <button disabled={busy} onClick={() => void send({ type:'stop' })}><MicOff/>停止收音</button>
          : s?.installed && <button className="primary" disabled={busy || muted || s.phase === 'installing'}
            onClick={() => void send({ type:'start', wake, commands })}><Mic/>开启语音输入</button>}
      </div>}
    </div>
  </Dialog>
}
