import { useState } from 'react'
import { createPortal } from 'react-dom'
import { ChevronRight, Link2, Link2Off, Trash2, UserRound } from 'lucide-react'
import { Dialog, IconButton } from './Controls'
import type { Action, Character, Session } from './api'

type Props = { s: Session; send: (type: Action, value?: string) => void }
const modes = { waiting: '待确认', matched: '自动', manual: '手动' }
const details = (c: Character) => c.level ? c.class + ' · ' + c.level + ' 级' : ''
const evidence: Record<string, string> = {
  confirmed: '本人确认',
  session: '沿用本次游戏登录',
  rank: '已关联角色升级',
  down: '成对阵亡记录',
}

export function ProfilePicker({ s, send, compact }: Props & { compact?: boolean }) {
  const [open, setOpen] = useState(false)
  const c = s.campaign
  const who = c.profiles?.find((p) => p.id === c.profile)
  if (!who) return <small className="warning">请退出旧后台以启用角色档案</small>
  const name = who.name || '档案 ' + c.profile
  const status = modes[c.identity]
  return (
    <>
      {compact ? (
        <IconButton label="角色档案" tip={'角色档案 · ' + name + ' · ' + status} onClick={() => setOpen(true)}>
          <UserRound />{c.locked && <i />}
        </IconButton>
      ) : <button className="profile-entry" aria-label="角色档案" title={name + ' · ' + status + ' · 管理角色档案'}
        onClick={() => setOpen(true)}>
        <UserRound />
        <span>{name}</span>
        <small data-mode={c.identity}>{status}</small>
        <ChevronRight />
      </button>}
      {open && createPortal(
        <Dialog title="角色档案" icon={<UserRound />} close={() => setOpen(false)}>
          <ProfileForm key={c.revision} s={s} send={send} />
        </Dialog>, document.body,
      )}
    </>
  )
}

function ProfileForm({ s, send }: Props) {
  const c = s.campaign
  const profiles = c.profiles!
  const who = profiles.find((p) => p.id === c.profile)!
  const [typed, setTyped] = useState('')
  const [unlink, confirm] = useState(false)
  const [deleting, remove] = useState<number>()
  const [reenable, enable] = useState(false)
  const target = profiles.find(p => p.id === deleting)
  const bound = (name: string) => profiles.some((p) => p.name === name)
  const candidates = c.candidates?.filter((a) => !bound(a.name)) || []
  const raw = typed.trim()
  const valid = /^[\p{L}\p{N}_]{1,40}$/u.test(raw)
  const bind = (name: string) => send('bind_profile', c.revision + ':' + name)
  return (
    <div className="profile-form">
      <div className="row overlay-option">
        <div>
          <strong>自动切换档案</strong>
          <p>{c.autoSwitch ? '组队时请核对。认错时在下方手选档案。' : '手选后固定档案，打开可恢复自动识别。'}</p>
        </div>
        <button role="switch" className="switch" aria-label="自动切换档案" aria-checked={c.autoSwitch}
          onClick={() => send('auto_switch', c.autoSwitch ? 'off' : 'on')} />
      </div>
      <div className="profile-choice">
        <label>
          本机档案
          <select aria-label="本机档案" value={c.profile} onChange={(e) => send('profile', e.target.value)}>
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name ? [p.name, details(p), '档案 ' + p.id].filter(Boolean).join(' · ') : '档案 ' + p.id + ' · 未关联'}
              </option>
            ))}
            {profiles.length < 256 && <option value="new">＋ 新建空白档案</option>}
          </select>
        </label>
        {c.canDelete && <IconButton label="删除档案" tip="删除本机档案，可选择要删除的档案"
          aria-haspopup="dialog" onClick={() => remove(c.profile)}><Trash2 /></IconButton>}
      </div>
      {who.name ? (
        <>
          <div className="profile-actor">
            <strong>{who.name}</strong>
            <p>{[details(who), c.locked ? '上次使用 · 尚未识别本次登录' : c.autoSwitch
              ? evidence[c.identitySource || ''] || '已确认 · 自动切换' : '手动固定'].filter(Boolean).join(' · ')}</p>
          </div>
          {unlink ? (
            <div>
              <p>保留档案 {c.profile} 的地图勾选，清除这个角色的本机顾问记忆和构筑目标。重新关联不会找回这些资料。</p>
              <div className="buttons">
                <button onClick={() => confirm(false)}>取消</button>
                <button onClick={() => bind('')}>确认解除</button>
              </div>
            </div>
          ) : (
            <div className="row">
              <button className="text-button" onClick={() => confirm(true)}><Link2Off />解除关联</button>
              {c.identity !== 'matched' && <button className="primary" onClick={() => bind(who.name)}>我在玩这个角色</button>}
            </div>
          )}
        </>
      ) : (
        <>
          <div>
            <strong>关联到档案 {c.profile} · 保留勾选</strong>
            <p>{candidates.length ? '近期系统记录可能含队友，点自己的角色即可关联。' : '从近期升级和阵亡详情里查找，也可以填入角色名。'}</p>
          </div>
          {candidates.length > 0 && <div className="profile-candidates">
            {candidates.map((actor) => (
              <button key={actor.name} onClick={() => bind(actor.name)}>
                <span>{actor.name}</span><small>{details(actor)}</small><Link2 />
              </button>
            ))}
          </div>}
          <form onSubmit={(e) => { e.preventDefault(); if (valid && !bound(raw)) bind(raw) }}>
            <input aria-label="角色名" value={typed} onChange={(e) => setTyped(e.target.value)}
              autoComplete="off" maxLength={40} placeholder="填写游戏里的完整角色名" />
            <button className="primary" disabled={!valid || bound(raw)}>关联</button>
          </form>
          {raw && (!valid || bound(raw)) && <p className="warning">
            {!valid ? '请输入文字、数字或下划线。' : '已关联此角色，请在上方选择对应档案。'}
          </p>}
        </>
      )}
      {c.explicitCreation && (
        <div>
          <p>新角色首次需手动关联。已有档案仍可自动切换。</p>
          {reenable ? <>
            <p>恢复后，新的成对阵亡记录可能为已删角色新建空白档。</p>
            <div className="buttons">
              <button onClick={() => enable(false)}>取消</button>
              <button onClick={() => send('allow_profile_creation', String(c.revision))}>确认恢复</button>
            </div>
          </> : <button className="text-button" onClick={() => enable(true)}>恢复自动建档</button>}
        </div>
      )}
      <p>角色名和地图勾选仅存本机。切换档案会清空本局对话和提醒，需重新进图。</p>
      {c.cleanupPending && <p className="warning" role="alert">旧角色已隔离。还有本机资料未能清除，篝火将重试。</p>}
      {c.saveError && <p className="warning" role="alert">{c.deleteError
        ? '删除未保存，原档案仍保留。请检查目录权限。' : '未能写入本机档案，本次修改只在本局有效。'}</p>}
      {target && (
        <Dialog title="删除本机档案？" icon={<Trash2 />} close={() => remove(undefined)}>
          <label>要删除的档案
            <select aria-label="要删除的档案" value={target.id} onChange={e => remove(Number(e.target.value))}>
              {profiles.map(p => <option key={p.id} value={p.id}>
                档案 {p.id} · {p.name || '未关联'}{p.id === c.profile ? '（当前）' : ''}
              </option>)}
            </select>
          </label>
          <div className="profile-actor">
            <strong>{target.name || '档案 ' + target.id}</strong>
            <p>删除本机档案 {target.id} 的角色关联、{target.marks ?? 0} 条进度、顾问记忆和构筑目标，无法撤销。游戏角色和其他档案不受影响。</p>
          </div>
          <div>
            {target.id === c.profile && <p>将切到空白档案，并清空本局对话、回城约定和提醒。</p>}
            {!!target.name && <p>以后新角色首次需手动关联，已有档案仍可自动切换。</p>}
            {c.deleteError && <p className="warning" role="alert">删除失败，已保留原档案。请检查目录权限。</p>}
          </div>
          <div className="buttons">
            <button onClick={() => remove(undefined)}>取消</button>
            <button className="profile-danger" onClick={() => send('delete_profile', c.revision + ':' + target.id)}>确认删除</button>
          </div>
        </Dialog>
      )}
    </div>
  )
}
