import { useState } from 'react'
import { Calculator, Check, ChevronRight, Download, FileInput, FilePenLine, HardDrive, Scale, Trash2 } from 'lucide-react'
import { IconButton } from '../../Controls'
import { display, plan, slots, sourceName, type Snapshot, type Source, type Tools } from './types'
import type { Edit } from './Routes'

const version = '0.28.0'
function Sources({ selected, set }: { selected: Source; set: (value: Source) => void }) {
  return <div className="bd-pair bd-source" role="group" aria-label="选择构筑">
    {(['target', 'current'] as const).map(s => <button type="button" aria-pressed={selected === s} key={s} onClick={() => set(s)}>{sourceName[s]}</button>)}
  </div>
}

function Summary({ value }: { value: Snapshot }) {
  return <div className="bd-card">
    <div className="bd-between">
      <strong>{display(value.skill) || '主技能待确认'}</strong>
      <small>{value.level} 级快照</small>
    </div>
    <p>{[display(value.class) || '职业待确认', value.ascendancy !== 'None' && display(value.ascendancy),
      value.tree && '天赋树 ' + value.tree].filter(Boolean).join(' · ')}</p>
    <details className="bd-fold">
      <summary>{value.passives} 个节点　·　{value.slots.length} 件装备</summary>
      {value.slots.length ? <ul>{value.slots.map(s =>
        <li key={s.slot}>{slots[s.slot] || s.slot}　{[display(s.name), display(s.base)].filter(Boolean).join(' · ')}</li>)}</ul> : <p>未找到已装备物品。</p>}
    </details>
    {value.restriction && <p className="bd-warn">{value.restriction}</p>}
    <small>{value.remembered ? '已为本角色加密保存' : '临时保留 · 约 ' + Math.ceil((value.left ?? 0) / 60) + ' 分钟后清除'}</small>
  </div>
}

export function ImportPanel({ state, act, go, source, choose, confirm, edit }: Tools & {
  source: Source; choose: (source: Source) => void; edit: Edit
}) {
  const [text, setText] = useState('')
  const [save, setSave] = useState(false)
  const [replace, setReplace] = useState(false)
  const selected = state[source]
  const target = source === 'target'
  function select(value: Source) {
    if (value === source) return
    setText(''); setSave(false); setReplace(false); choose(value)
  }
  function submit() {
    act({ type: 'import', source, text, remember: save }, () => {
      setText(''); setSave(false); setReplace(false)
    })
  }
  function create() {
    if (!selected) return
    const p = plan()
    p.title = [...(display(selected.skill) || display(selected.ascendancy) || '')].slice(0, 40).join('')
    p.skill = [...display(selected.skill)].slice(0, 48).join('')
    p.stages[0].level = selected.level
    edit(p)
  }
  return <>
    <Sources selected={source} set={select}/>
    <p>{target ? '目标构筑只作参考，不会改变你的装备和跟练进度。'
      : '粘贴自己的 PoB2 快照。它不会随游戏实时变化，请定期更新。'}</p>
    {selected && !replace ? <>
      <Summary value={selected}/>
      <div className="bd-actions">
        <button onClick={() => setReplace(true)}><FileInput />替换</button>
        <IconButton label={'移除' + sourceName[source] + '构筑'} onClick={() =>
          confirm('移除这份快照？', '同时清除相关试算结果，保留手写路线。', () => act({ type: 'discard', source }))}>
          <Trash2 />
        </IconButton>
        {target && state.verified && !state.storageError && <IconButton label="用目标技能和等级新建路线" onClick={create}>
          <FilePenLine />
        </IconButton>}
        {!selected.restriction && <button className="primary bd-push" onClick={() => go('compare')}><Scale />试算</button>}
      </div>
    </> : <form className="bd-stack" onSubmit={e => {
      e.preventDefault()
      if (replace && selected) {
        confirm('替换' + sourceName[source] + '构筑？', (selected.remembered && !save ? '旧的本地保存会被移除，新快照只临时保留。' : '会同时清除上次试算结果。') + '导入失败时原记录保留。', submit)
      } else submit()
    }}>
      <label>PoB2 构筑码或 XML
        <textarea aria-label="PoB2 构筑码或 XML" value={text} maxLength={524289} spellCheck={false} rows={5} onChange={e => setText(e.target.value)}
          placeholder="直接粘贴内容，不接受网址或文件路径" />
      </label>
      {!!state.verified && !state.storageError && <label className="bd-checkbox">
        <input type="checkbox" checked={save} onChange={e => setSave(e.target.checked)} />
        为这个角色加密保存在本机
      </label>}
      <small>{save ? '可随时移除。本次输入不会上传。' : '仅在本机保留 15 分钟。换档、新话题或退出后台即清除。'}</small>
      <div className="bd-actions bd-footer">
        {selected && replace && <button type="button" onClick={() => { setReplace(false); setText(''); setSave(false) }}>取消替换</button>}
        <button type="submit" disabled={!text.trim()} className="primary bd-push"><Check />导入{sourceName[source]}构筑</button>
      </div>
    </form>}
  </>
}

function Installer({ state, act, confirm }: Pick<Tools, 'state' | 'act' | 'confirm'>) {
  return <div className="bd-card">
    <div className="bd-between"><strong>社区版 PoB2　{version}</strong><small>{state.installed ? '已安装' : '可选'}</small></div>
    {!state.installed && <p>安装后可在本机核算换装差异。每次手动开始，算完即退出。写路线和导入无需安装。</p>}
    <details className="bd-fold">
      <summary>来源、许可和离线安装</summary>
      <p>来自 GitHub 的 PathOfBuildingCommunity/PathOfBuilding-PoE2 v{version}，另取同提交的两个无界面入口。下载和启动前核对 SHA-256。</p>
      <p>主代码 MIT，© 2016 David Gowor。物品数据等权利归 Grinding Gear Games，其他组件许可见计算器目录的 LICENSE.md。</p>
      <p>本机目录为 %LOCALAPPDATA%\Campfire\v1\bd-pob2-0.28.0。离线时在同级 bd-offline 文件夹准备 portable.zip、HeadlessWrapper.lua 和 _SimpleGraphic.def.lua。有此文件夹时只核对本地文件。</p>
    </details>
    <div className="bd-actions">
      {state.installed ?
        <button disabled={!!state.job} onClick={() => confirm('移除计算器？', '将移除本机共用的 PoB2 模块和试算结果，保留角色路线与快照。',
          () => act({ type: 'uninstall' }))}><Trash2 />移除计算器</button>
        : <button className="primary" disabled={!!state.job} onClick={() =>
          confirm(state.offlinePackage ? '从本机离线安装 PoB2？' : '下载并安装 PoB2？',
            (state.offlinePackage
              ? '已发现本机 bd-offline。仅校验该目录的 0.28.0 固定文件，约需 45 MiB 空间。不会联网。'
              : '从 GitHub 及其文件服务获取社区版 0.28.0，约 473 MiB，需约 600 MiB 可用空间。不会上传构筑。')
              + '主代码为 MIT 许可，游戏数据及第三方组件保留各自权利。可在「管理 BD」移除。',
            () => act({ type: 'install', version, offline: state.offlinePackage }))}><Download />{state.problem ? '重试安装' : state.offlinePackage ? '离线安装' : '安装计算器'}</button>}
    </div>
  </div>
}

export function Manage({ state, act, confirm, go }: Tools) {
  return <>
    <Installer state={state} act={act} confirm={confirm}/>
    <div className="bd-card">
      <strong>当前角色数据</strong>
      <p>{state.verified ? '仅清除这个角色的 BD 路线、快照与换装结果。地图清单和其他角色保留。'
        : '等待档案确认。可在「目标和当前」中移除临时快照。'}</p>
      <div className="bd-actions">
        <button onClick={() => go('import')}><FileInput />目标和当前</button>
        <button disabled={!state.verified} onClick={() => confirm('清空本档 BD？', '本角色的路线、进度和构筑快照将永久删除。此操作不可撤销。',
          () => act({ type: 'purge' }, () => go('home')))}><Trash2 />清空本档</button>
      </div>
    </div>
  </>
}

export function Compare({ state, go, act, confirm, source, choose }: Tools & { source: Source; choose: (s: Source) => void }) {
  const base = state[source]
  const other = source === 'current' ? 'target' : 'current'
  const [kind, setKind] = useState<'base' | 'paste' | 'other'>('base')
  const [slot, select] = useState('')
  const [text, setText] = useState('')
  const options = base?.slots.filter(item => item.replaceable && (kind === 'paste'
    ? ['Boots', 'Ring 1', 'Ring 2'].includes(item.slot)
    : state[other]?.slots.some(s => s.slot === item.slot))) ?? []
  const enabled = !state.job && !!base && !base.restriction && state.installed
    && (kind === 'base' || (options.some(s => s.slot === slot) && (kind === 'other' || !!text.trim())))
  function change(next: typeof kind) {
    setKind(next); select(''); setText('')
  }
  return <>
    <Sources selected={source} set={s => { if (s !== source) { choose(s); change('base') } }} />
    {!base ? <>
      <p>还没有「{sourceName[source]}」的构筑。请先导入，或切到另一份作为基线。</p>
      <button onClick={() => go('import')}><FileInput />导入构筑<ChevronRight /></button>
    </> : <>
      <div className="bd-card">
        <div className="bd-between"><strong>{display(base.skill) || '主技能待核'}</strong><small>{base.level} 级 · {display(base.class)}</small></div>
        <p>{source === 'target' ? '本次只算目标构筑，不能代表你当前的装备。' : '以当前快照为准，游戏中后来换的装备不会自动同步。'}</p>
        {base.restriction && <p className="bd-warn">{base.restriction}</p>}
      </div>
      {base.restriction ? <button onClick={() => go('import')}><FileInput />查看构筑</button>
        : state.installed ? <>
          <div className="bd-actions">
            <button aria-pressed={kind === 'base'} onClick={() => change('base')}>仅算基线</button>
            <button aria-pressed={kind === 'paste'} onClick={() => change('paste')}>粘贴换装</button>
            <button aria-pressed={kind === 'other'} onClick={() => change('other')}>另一份同槽</button>
          </div>
          {kind !== 'base' && (options.length ? <>
            <label>替换部位<select aria-label="替换部位" value={slot} onChange={e => { select(e.target.value); setText('') }}>
              <option value="" disabled>选择基线中的一件装备</option>
              {options.map(s => <option key={s.slot} value={s.slot}>{slots[s.slot]} · {s.name}</option>)}
            </select></label>
            {kind === 'paste' ? <>
              <label>候选装备<textarea aria-label="候选装备" value={text} maxLength={4097} rows={4}
                placeholder="粘贴完整物品文本，保留基底、物品等级和词缀" onChange={e => setText(e.target.value)} /></label>
              <details className="bd-fold"><summary>支持哪些物品？</summary>
                <p>固定数值稀有戒指支持红玉、蓝玉、黄玉、紫晶、锻铁和青金。鞋子支持粗制、铁锻、青铜、坚石胫甲及英文 PoB2 普通稀有鞋。</p>
                <p>支持常见生命、抗性、攻击附加伤害等词缀。鞋子可带移速、护甲和品质。范围值、未知词缀或不匹配的防御值会停止试算。</p>
              </details>
            </> : <p>只从「{sourceName[other]}」取对应的稀有装备{slot && ' · ' + state[other]?.slots.find(s => s.slot === slot)?.name}。保留基线的天赋、技能和配置。</p>}
          </> : <p>{kind === 'paste' ? '基线需先装备戒指或鞋子。' : '请在两份构筑中装备同槽的戒指、鞋子、头盔、胸甲、手套、项链或腰带。'}</p>)}
          <small>仅支持 1_0 天赋树。换装后会复原并复算，不改快照。国服赛季和持续回复请另核。</small>
          <div className="bd-actions bd-footer">
            <button onClick={() => go('import')}><FileInput />查看构筑</button>
            <button disabled={!enabled} className="primary bd-push" onClick={() =>
              act({ type: 'run', source, candidate: kind === 'base' ? null : kind === 'other'
                ? { type: 'other', slot } : { type: 'paste', slot, item: text } })}>
              <Calculator />{kind === 'base' ? '计算基线' : '同槽试算'}
            </button>
          </div>
        </> : null}
    </>}
    {!state.installed && <Installer state={state} act={act} confirm={confirm}/>}
    {state.installed && !base && <button onClick={() => go('manage')}><HardDrive />管理计算器</button>}
    {state.report && <button onClick={() => go('report')}><Scale />查看上次结果</button>}
  </>
}
