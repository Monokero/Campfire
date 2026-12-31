import { useRef, useState } from 'react'
import { ChartNoAxesColumn, Settings2 } from 'lucide-react'
import { configureDeepSeek, dispatch, type KeyOperation, type Session } from './api'
import { Dialog } from './Controls'
import { UsageDialog } from './ModelUsage'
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
  incomplete: '本次回答不完整。',
  removed: '已删除本机密钥。',
}
type Props = {
  s: Session
  close: () => void
  sync: (s: Session) => void
}

export function ModelSettings({ s, close, sync }: Props) {
  const info = s.deepseek
  const active: Choice = info?.enabled ? 'deepseek' : s.model ? 'ollama' : 'local'
  const [choice, choose] = useState(active)
  const [name, edit] = useState(s.model)
  const [usageOpen, showUsage] = useState(false)
  // A draft applies to just one provider. Switching tabs does not persist it.
  const [draft, setDraft] = useState<boolean>()
  const [contextDraft, setContextDraft] = useState<boolean>()
  const automatic = s.modelSettings?.startup === choice
  const auto = draft ?? automatic
  const changed = automatic !== auto
  const saveError = s.modelSettings?.saveError
  // Keep typed credentials out of the session, React state and the action queue.
  const input = useRef<HTMLInputElement>(null)
  const [typed, setTyped] = useState(false)
  const [pending, setPending] = useState(false)
  const [error, fail] = useState('')
  const [confirmDelete, confirm] = useState(false)
  const [showResult, report] = useState(info?.status === 'testing')
  const testing = info?.status === 'testing'
  const empty = !typed && !info?.saved
  const sameOllama = active === 'ollama' && name.trim() === s.model
  const existing = info?.enabled && !typed
  const context = contextDraft ?? (!typed && !!info?.context)
  const contextChanged = context !== !!info?.context || !!info?.contextSaveError
  const enable: KeyOperation = context ? auto ? 'enable_auto_context' : 'enable_context'
    : auto ? 'enable_auto' : 'enable'
  const newBinding = automatic && (choice === 'deepseek' ? typed : !sameOllama)
  const validModel = /^[a-zA-Z0-9_./:-]{1,80}$/.test(name.trim()) && !/cloud|sk-[a-z0-9_-]{8,}/i.test(name)
  function change() {
    report(false)
    fail('')
    confirm(false)
    const next = !!input.current?.value.trim()
    // Consent for either setting applies only to the key it was saved with.
    if (typed !== next && info?.saved) {
      setDraft(next ? false : undefined)
      setContextDraft(next ? false : undefined)
    }
    setTyped(next)
  }
  async function save(operation: KeyOperation | 'startup' | 'model') {
    if (pending) return
    const key = operation === 'delete' || operation === 'startup' ? '' : input.current?.value.trim() || ''
    if (key && !/^sk-[A-Za-z0-9_-]{13,253}$/.test(key)) {
      fail('请填写完整的 DeepSeek API Key，以 sk- 开头且不含空格。')
      return
    }
    setPending(true)
    fail('')
    confirm(false)
    try {
      const result = operation === 'startup' ? await dispatch('model_startup', auto ? choice : 'off')
        : operation === 'model' ? await dispatch(choice === 'ollama' && auto ? 'model_auto' : 'model',
          choice === 'ollama' ? name.trim() : '')
        : await configureDeepSeek(operation, key)
      sync(result)
      report(operation !== 'startup')
      const saved = operation.startsWith('enable') && result.deepseek?.enabled && result.deepseek.status === 'saved'
      if ((operation === 'delete' || saved) && input.current) {
        input.current.value = ''
        setTyped(false)
        setContextDraft(undefined)
      }
      if (operation === 'delete') setDraft(undefined)
      if (operation === 'test' || result.modelSettings?.saveError) return
      if (operation === 'startup') {
        if (result.modelSettings?.startup === (auto ? choice : 'off')) setDraft(undefined)
        else fail('模型状态已变化，请重新选择并保存。')
      } else if (operation === 'model' && choice === 'ollama' && result.model !== name.trim()) {
        fail('模型名未被接受，请检查 ollama list 中的名称。')
      } else if (saved && !result.deepseek?.contextSaveError && !!result.deepseek?.context !== context) {
        fail('连续对话未生效，请检查后台版本和本机保存权限。')
      } else if (operation === 'model' || (saved && !result.deepseek?.contextSaveError)) close()
    } catch {
      // IPC diagnostics may include invalid input. Never display or log them.
      fail('设置未送达，请检查后台版本和本机加密权限。')
    } finally {
      setPending(false)
    }
  }
  const startupControl = s.modelSettings && (
    <div className="model-startup">
      <label>
        <input type="checkbox" aria-label="随篝火启动自动启用" checked={auto}
          disabled={pending || testing} onChange={(e) => setDraft(e.target.checked)} />
        随篝火启动自动启用
        <span className={changed || newBinding || saveError ? 'unsaved' : ''}>
          {changed || newBinding || saveError ? '待保存' : auto ? '已保存' : '已关闭'}
        </span>
      </label>
      <p>{auto
        ? '每次打开篝火时启用 ' + labels[choice] + '，不设置 Windows 开机自启。'
        : newBinding ? '更换后，原有自动启用设置将关闭。需要继续使用时请重新勾选。'
        : changed && active === choice
          ? '保存后，本次仍可使用，下次打开篝火回到本地引导。'
          : '仅本次启用。完全退出篝火后，下次使用本地引导。'}</p>
    </div>
  )
  return (
    <Dialog title="模型设置" icon={<Settings2 />} close={close} headerAction={
      s.usage && <button className="text-button usage-link" aria-haspopup="dialog"
        onClick={() => showUsage(true)}><ChartNoAxesColumn />模型用量</button>
    }>
      <div className="model-choice" role="group" aria-label="自由问答模型">
        {(Object.keys(labels) as Choice[]).map((id) =>
          <button key={id} type="button" disabled={pending} aria-pressed={choice === id}
            onClick={() => {
              if (choice === id) return
              choose(id)
              edit(s.model)
              setDraft(undefined)
              setContextDraft(undefined)
              confirm(false)
              fail('')
              setTyped(false)
              report(false)
            }}>
            {labels[id]}
          </button>)}
      </div>
      {saveError && <p className="warning" role="alert">自动启用设置未能保存，重启后可能沿用旧设置。请检查目录权限并重试。</p>}
      {!s.modelSettings && <p className="warning">请从托盘完全退出旧版，再打开新版使用自动启用和用量统计。</p>}
      {error && <p className="warning" role="alert">{error}</p>}
      {choice === 'local' ? (
        <>
          <p>地图核对、回城提醒和分步提示都在本机处理。遇到常见问题，篝火会给你一条线索。</p>
          {active !== 'local' && <p>切回本地将立即停用 {labels[active]} 并关闭自动启用。{info?.saved && '已存密钥仍保留在本机。'}</p>}
          <div className="buttons">
            <button onClick={close}>取消</button>
            <button className="primary" disabled={pending} onClick={() => save('model')}>
              {active === 'local' ? '保持本地引导' : '切回本地引导'}
            </button>
          </div>
        </>
      ) : choice === 'ollama' ? (
        <>
          <p>填写本地模型名。自由提问会将本模型最近至多 6 条问答消息、游戏名和同区阵亡次数发到本机 11434 端口。报点和提醒留在篝火。</p>
          <input key="ollama" aria-label="本地模型名" maxLength={80}
            placeholder="填写 ollama list 显示的本地模型名"
            value={name} onChange={(e) => {
              const next = e.target.value
              if (automatic && sameOllama !== (next.trim() === s.model)) setDraft(sameOllama ? false : undefined)
              edit(next)
            }} />
          {name.trim() && !validModel && <p className="warning">请填写纯本地模型名，只使用英文字母、数字和 _ . / : -</p>}
          {startupControl}
          <div className="buttons">
            <button onClick={close}>取消</button>
            <button className="primary" disabled={pending || !validModel || (sameOllama && !changed && !saveError)}
              onClick={() => save(sameOllama ? 'startup' : 'model')}>
              {sameOllama ? changed || saveError ? '保存设置' : '已启用' : '使用模型'}
            </button>
          </div>
        </>
      ) : !info ? (
        <p>请先从托盘完全退出旧版篝火，再打开新版以配置 DeepSeek。</p>
      ) : (
        <section className="cloud-settings" aria-label="DeepSeek 设置">
          <div>
            <strong>DeepSeek Flash · 按量计费</strong>
            <p>自由提问会发给 DeepSeek，附游戏名、已确认的地图名和同区近 8 分钟阵亡数。图文顾问另行确认，BD 草稿中的等级可删改。请避开隐私。</p>
          </div>
          <label>API Key{info.saved && ' · 已在本机加密保存'}
            <input key="deepseek" type="password" ref={input} aria-label="DeepSeek API Key"
              spellCheck={false} autoComplete="new-password" autoCapitalize="none" disabled={pending || testing}
              placeholder={info.saved ? '留空使用已存密钥，填入新密钥可替换' : '输入 sk- 开头的密钥'}
              onChange={change} />
          </label>
          <p role="status">
            {(confirmDelete && '删除后会停用 DeepSeek 并关闭其自动启用，不会撤销平台密钥。') ||
              (showResult && notices[info.status]) || '测试只查询模型列表。密钥由当前 Windows 账户加密保存。'}
          </p>
          {info.context === undefined ? (
            <p className="warning">当前仅支持单轮提问。请从托盘完全退出旧版，再打开新版使用连续对话。</p>
          ) : (
            <div className="model-startup">
              <label>
                <input type="checkbox" aria-label="连续对话" aria-describedby="context-scope" checked={context}
                  disabled={pending || testing} onChange={(e) => setContextDraft(e.target.checked)} />
                连续对话
                <span className={contextChanged || (typed && context) ? 'unsaved' : ''}>
                  {contextChanged || (typed && context) ? '待保存' : context ? '已保存' : '已关闭'}
                </span>
              </label>
              <p id="context-scope">可接着刚才的提醒聊。提问时附最近一条相关攻略提示及奖励资料、开启后最多 3 轮问答和当时的地图。10 分钟无互动或重启后清空。</p>
              <p>{context ? '同一密钥记住此选择。可在聊天栏清空上下文。'
                : info.context && !typed ? '保存后清空上下文，后续只发本次提问。'
                : '单轮提问不附提醒或历史问答。'}</p>
              {info.contextSaveError && <p className="warning" role="alert">偏好保存失败，当前仅用单轮。请检查目录权限并重试。</p>}
            </div>
          )}
          {startupControl}
          <div className="buttons">
            {info.saved && <button className="forget-key" disabled={pending}
              onClick={() => confirmDelete ? save('delete') : confirm(true)}>
              {confirmDelete ? '确认删除' : '删除密钥'}
            </button>}
            <button disabled={pending || testing || empty} onClick={() => save('test')}>测试连接</button>
            <button className="primary" disabled={pending || testing || empty || (existing && !contextChanged && !changed && !saveError)}
              onClick={() => save(existing && !contextChanged ? 'startup' : enable)}>
              {existing ? contextChanged || changed || saveError ? '保存设置' : '已启用'
                : typed || !info.saved ? info.saved ? '替换并启用' : '保存并启用' : '启用'}
            </button>
          </div>
        </section>
      )}
      {usageOpen && s.usage && <UsageDialog usage={s.usage} close={() => showUsage(false)} />}
    </Dialog>
  )
}
