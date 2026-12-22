import { useState } from 'react'
import { createPortal } from 'react-dom'
import { ChevronRight, Link2, Link2Off, UserRound } from 'lucide-react'
import { Dialog } from './Controls'
import type { Action, Character, Session } from './api'

type Props = { s: Session; send: (type: Action, value?: string) => void }
const modes = { waiting: '待确认', matched: '自动', manual: '手动' }
const details = (c: Character) => c.level ? c.class + ' · ' + c.level + ' 级' : ''

export function ProfilePicker({ s, send }: Props) {
  const [open, setOpen] = useState(false)
  const c = s.campaign
  const who = c.profiles?.find((p) => p.id === c.profile)
  if (!who) return <small className="warning">请退出旧后台以启用角色档案</small>
  const name = who.name || '档案 ' + c.profile
  const status = modes[c.identity]
  return (
    <>
      <button className="profile-entry" aria-label="角色档案" title={name + ' · ' + status + ' · 管理角色档案'}
        onClick={() => setOpen(true)}>
        <UserRound />
        <span>{name}</span>
        <small data-mode={c.identity}>{status}</small>
        <ChevronRight />
      </button>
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
          <p>{c.autoSwitch ? '按本局角色记录识别，组队时请核对。' : '手动选择后固定档案，打开可恢复自动识别。'}</p>
        </div>
        <button role="switch" className="switch" aria-label="自动切换档案" aria-checked={c.autoSwitch}
          onClick={() => send('auto_switch', c.autoSwitch ? 'off' : 'on')} />
      </div>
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
      {who.name ? (
        <>
          <div className="profile-actor">
            <strong>{who.name}</strong>
            <p>{[details(who), c.locked ? '上次使用 · 本局待确认' : c.autoSwitch ? '已确认 · 自动切换' : '手动固定'].filter(Boolean).join(' · ')}</p>
          </div>
          {unlink ? (
            <div>
              <p>解除关联会保留档案 {c.profile} 的勾选，之后可以重新关联角色。</p>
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
      <p>角色名和进度只保存在本机。切换档案会清空本局对话和提醒。确认本档可恢复当前地图的待办，换到其他档案需重新进图。</p>
      {c.saveError && <p className="warning">未能写入本机档案，本次修改只在本局有效。</p>}
    </div>
  )
}
