import { useRef, useState } from 'react'
import { Settings2 } from 'lucide-react'
import { configureDeepSeek, type Action, type KeyOperation, type Session } from './api'
import { Dialog } from './Controls'
import './model-settings.css'

const labels = { local: '本地引导', ollama: 'Ollama', deepseek: 'DeepSeek' }
type Choice = keyof typeof labels
const notices: Record<string, string> = {
  testing: '正在查询 DeepSeek 模型列表…',
  ok: '连接成功，已确认 Flash 可用。测试不保存密钥，也不核验余额。',
  invalid: '密钥被拒绝，请检查密钥和访问权限。',
  storage: '无法读取或保存本机密钥。请检查当前 Windows 账户和目录权限。',
  missing: '本机没有保存密钥。请先填写。',
  format: '请检查密钥格式。',
  balance: 'DeepSeek 账户余额不足。',
  rate_limit: '请求过于频繁，请稍后重试。',
  offline: '无法连接 DeepSeek，请检查网络。',
  timeout: '连接超时，请稍后再试。',
  failed: '服务未返回有效结果，请稍后再试。',
  blocked: '无法确认安全连接，请检查网络环境。',
  removed: '已删除本机密钥。',
}
type Props = {
  s: Session
  send: (action: Action, value?: string) => void
  close: () => void
  sync: (s: Session) => void
}

export function ModelSettings({ s, send, close, sync }: Props) {
  const info = s.deepseek
  const active: Choice = info?.enabled ? 'deepseek' : s.model ? 'ollama' : 'local'
  const [choice, choose] = useState(active)
  const [name, edit] = useState(s.model)
  // Keep typed credentials out of the session, React state and the action queue.
  const input = useRef<HTMLInputElement>(null)
  const [typed, setTyped] = useState(false)
  const [pending, setPending] = useState(false)
  const [error, fail] = useState('')
  const [confirmDelete, confirm] = useState(false)
  const [showResult, report] = useState(info?.status === 'testing')
  const testing = info?.status === 'testing'
  const empty = !typed && !info?.saved
  function change() {
    report(false)
    fail('')
    confirm(false)
    setTyped(!!input.current?.value.trim())
  }
  async function save(operation: KeyOperation) {
    if (pending || !info) return
    const key = operation === 'delete' ? '' : input.current?.value.trim() || ''
    if (key && !/^sk-[A-Za-z0-9_-]{13,253}$/.test(key)) {
      fail('请填写完整的 DeepSeek API Key，以 sk- 开头且不含空格。')
      return
    }
    setPending(true)
    fail('')
    confirm(false)
    try {
      const result = await configureDeepSeek(operation, key)
      sync(result)
      report(true)
      if (operation === 'delete' && input.current) {
        input.current.value = ''
        setTyped(false)
      }
      if (operation === 'enable' && result.deepseek?.enabled) close()
    } catch {
      // IPC diagnostics may include invalid input. Never display or log them.
      fail('设置未送达，请检查后台版本和本机加密权限。')
    } finally {
      setPending(false)
    }
  }
  return (
    <Dialog title="模型设置" icon={<Settings2 />} close={close}>
      <div className="model-choice" role="group" aria-label="自由问答模型">
        {(Object.keys(labels) as Choice[]).map((id) =>
          <button key={id} type="button" disabled={pending} aria-pressed={choice === id}
            onClick={() => { if (choice !== id) { choose(id); confirm(false); fail(''); setTyped(false); report(false) } }}>
            {labels[id]}
          </button>)}
      </div>
      {choice === 'local' ? (
        <>
          <p>地图核对、回城提醒和分步提示都在本机处理。遇到常见问题，篝火会给你一条线索。</p>
          <div className="buttons">
            <button onClick={close}>取消</button>
            <button className="primary" onClick={() => { send('model', ''); close() }}>
              {active === 'local' ? '保持本地引导' : '切回本地引导'}
            </button>
          </div>
        </>
      ) : choice === 'ollama' ? (
        <>
          <p>填写本地运行的模型名。自由提问会把最近 6 条对话和阵亡次数发到本机 11434 端口。报点和提醒仍由规则处理。</p>
          <input key="ollama" aria-label="本地模型名" maxLength={80}
            placeholder="填写 ollama list 显示的本地模型名"
            value={name} onChange={(e) => edit(e.target.value)} />
          <div className="buttons">
            <button onClick={close}>取消</button>
            <button className="primary" disabled={!name.trim() || /cloud|sk-[a-z0-9_-]{8,}/i.test(name)}
              onClick={() => { send('model', name.trim()); close() }}>使用模型</button>
          </div>
        </>
      ) : !info ? (
        <p>请先从托盘完全退出旧版篝火，再打开新版以配置 DeepSeek。</p>
      ) : (
        <section className="cloud-settings" aria-label="DeepSeek 设置">
          <div>
            <strong>DeepSeek Flash · 按量计费</strong>
            <p>本地规则优先。自由问答向 DeepSeek 发送本次提问、游戏名、已确认的地图名和同区近 8 分钟阵亡数。不附历史对话、档案或日志，请勿输入个人信息。</p>
          </div>
          <label>API Key{info.saved && ' · 已在本机加密保存'}
            <input key="deepseek" type="password" ref={input} aria-label="DeepSeek API Key"
              spellCheck={false} autoComplete="new-password" autoCapitalize="none" disabled={pending || testing}
              placeholder={info.saved ? '留空使用已存密钥，填入新密钥可替换' : '输入 sk- 开头的密钥'}
              onChange={change} />
          </label>
          <p className={error ? 'warning' : ''} role="status">
            {error || (showResult && notices[info.status]) ||
              '测试只查询模型列表。密钥由当前 Windows 账户加密保存，完全退出后需重新启用。'}
          </p>
          <div className="buttons">
            {info.saved && <button className="forget-key" disabled={pending}
              onClick={() => confirmDelete ? save('delete') : confirm(true)}>
              {confirmDelete ? '确认删除' : '删除密钥'}
            </button>}
            <button disabled={pending || testing || empty} onClick={() => save('test')}>测试连接</button>
            <button className="primary" disabled={pending || testing || empty || (info.enabled && !typed)}
              onClick={() => save('enable')}>
              {typed || !info.saved ? info.saved ? '替换并启用' : '保存并启用' : info.enabled ? '已启用' : '启用'}
            </button>
          </div>
        </section>
      )}
    </Dialog>
  )
}
