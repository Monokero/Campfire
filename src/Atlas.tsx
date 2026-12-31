import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  BookOpen,
  Check,
  CheckSquare,
  ChevronRight,
  Circle,
  Compass,
  ExternalLink,
  MapPinned,
  Search,
  Sparkles,
  Square,
  SquareMinus,
  X,
} from 'lucide-react'
import { oldCoreHint, type Action, type Session } from './api'
import data from '../data/poe2-cn.json'
import { IconButton } from './Controls'
import { ProfilePicker } from './ProfilePicker'
import './atlas.css'

type Props = { s: Session; send: (action: Action, value?: string) => void }
type RecordArea = (typeof data.maps)[number]
type Item = RecordArea['rewards'][number] & { linked?: string[] }
type Area = Omit<RecordArea, 'rewards'> & { aliases?: string[]; quiet?: boolean; rewards: Item[] }
const maps: Area[] = data.maps
const chapters = data.chapters
const tracked = ['必拿', '推荐'] as const
const rewards = maps.flatMap((a) => a.rewards)
const statuses = { unsure: '待核对', pending: '还没领', done: '已完成', skipped: '跳过' }
const byKey = (key: string) => maps.find((m) => m.rewards.some((r) => r.key === key))
const parentOf = (key: string) => rewards.find((item) => item.linked?.includes(key))
const current = (s: Session) => maps.find((a) => a.name === s.campaign.area)
const active = (s: Session) => {
  const here = current(s)
  return here && here.kind !== '城镇' ? here : byKey(s.campaign.next) || byKey(s.campaign.focus) || here
}
const done = (s: Session, items: Item[]) =>
  items.filter((r) => s.campaign.marks[r.key] === 'done').length
const label = (s: Session, r: Item) => statuses[s.campaign.marks[r.key] || 'unsure']
const normalize = (text: string) => text.normalize('NFKC').toLowerCase().replace(/\s+/g, '')
function searchTerm(text: string) {
  return normalize(text)
    .replace(/装备(打孔|加孔|增嵌)/g, '巧匠石')
    .replace(/技能加孔|(?:技能)?打孔/g, '工匠石')
    .replace(/宝石匠?棱镜/g, '宝石匠的棱镜')
}
function matches(r: Item, query: string) {
  if (['工匠石', '巧匠石', '宝石匠的棱镜'].some((item) => query.endsWith(item)))
    return [r.title, r.check, r.value].some((field) => normalize(field).includes(query))
  // Also match common shorthand like “4级宝石” for “4级未切割的技能宝石”.
  const gem = normalize(r.value).replace(/未切割的?/g, '')
  const short = gem.replace(/(技能|辅助|精魂)宝石/g, '宝石')
  return [r.title, r.type, r.priority, r.check, r.value, r.answer, gem, short]
    .some((text) => normalize(text).includes(query))
}

function RewardProgress({ s, items, bars = false }: { s: Session; items: Item[]; bars?: boolean }) {
  return (
    <div className="reward-progress">
      {tracked.map((tier) => {
        const group = items.filter((r) => r.priority === tier)
        const count = done(s, group)
        return (
          <div key={tier} data-priority={tier}>
            <span>{tier === '必拿' ? '永久' : tier}</span>
            <strong>{count} / {group.length}</strong>
            {bars && <progress aria-hidden="true" value={count} max={group.length || 1} />}
          </div>
        )
      })}
    </div>
  )
}
function Reference({ page, title }: { page: string; title: string }) {
  const [failed, fail] = useState(false)
  const url = 'https://poe2db.tw/cn/' + page
  return (
    <>
      {failed ? (
        <code>{url}</code>
      ) : (
        <button
          className="ref"
          title={url}
          onClick={() => invoke('reference', { page }).catch(() => fail(true))}
        >
          {title}
          <ExternalLink />
        </button>
      )}
    </>
  )
}
function Status({ r, s, send }: Props & { r: Item }) {
  return (
    <div className="checks" role="group" aria-label={r.title + '的状态'}>
      {Object.entries(statuses).map(([k, v]) => (
        <button key={k} disabled={!s.overlay?.priorities || s.campaign.locked} aria-pressed={v === label(s, r)} onClick={() => send('mark', r.key + ':' + k)}>
          {v}
        </button>
      ))}
    </div>
  )
}

export function MapReason({ s }: { s: Session }) {
  const key = s.campaign.next
  const a = byKey(key)
  const r = a?.rewards.find((r) => r.key === key)
  if (!a || !r) return null
  return (
    <div className="map-reason">
      {a.name} · {r.title}
      <br />
      {s.campaign.marks[key] === 'pending' ? '你已标记还没领' : '本局到过，领取情况未知'}
    </div>
  )
}

export function MapSummary({ s, send, browse }: Props & { browse: () => void }) {
  const c = s.campaign
  const zone = active(s)
  const outdated = !s.overlay?.priorities
  if (!c.profile)
    return <section className="block subtle">请完全退出旧版后台，再打开新版地图清单。</section>
  return (
    <section className="block atlas-summary">
      <div className="row">
        <h2>
          <MapPinned />
          地图清单
        </h2>
        <button className="watch" onClick={browse}>
          全部 {maps.length} 图
        </button>
      </div>
      <ProfilePicker s={s} send={send} />
      <div className="zone-card">
        <button className="zone-open" onClick={browse}>
          <span className="row">
            <b>{zone?.name || '剧情地图'}</b>
            <ChevronRight />
          </span>
          {!zone?.rewards.length && (zone?.tip || '按区域查看永久奖励与容易错过的支线。')}
        </button>
        {zone?.rewards.map((r) => {
          const checked = c.marks[r.key] === 'done'
          const skipped = c.marks[r.key] === 'skipped'
          const Mark = checked ? CheckSquare : skipped ? SquareMinus : Square
          return (
            <div className="zone-task" data-priority={r.priority} key={r.key}>
              <button
                role="checkbox"
                aria-checked={checked}
                disabled={outdated || c.locked}
                title={label(s, r) + ' · ' + (checked ? '撤销完成' : '确认完成')}
                onClick={() => send('mark', r.key + (checked ? ':unsure' : ':done'))}
              >
                <Mark />
                <span>
                  <small>{r.priority}</small>{r.title}
                  <span>{skipped ? '已跳过' : r.value}</span>
                </span>
              </button>
              <IconButton label={'给个线索 · ' + r.title} disabled={outdated} onClick={() => send('clue', r.key)}>
                <Sparkles />
              </IconButton>
            </div>
          )
        })}
      </div>
      <RewardProgress s={s} items={rewards} bars />
      {outdated && <p className="warning">{oldCoreHint}</p>}
      {c.saveError && (
        <p role="alert" className="warning">
          进度暂时只能保留在本局，请检查本地存档。
        </p>
      )}
    </section>
  )
}

export function Atlas({ s, send, close }: Props & { close: () => void }) {
  const [initial] = useState(() => active(s) || maps[0])
  const ref = useRef<HTMLDialogElement>(null)
  const [act, chapter] = useState(initial.act)
  const [filter, mode] = useState('全部')
  const [text, search] = useState('')
  const [selected, select] = useState(initial)
  const [browsing, browse] = useState(false)
  const c = s.campaign
  const outdated = !s.overlay?.priorities
  const query = searchTerm(text)
  const visible = maps.filter(
    (a) =>
      (query
        ? [a.name, ...(a.aliases ?? [])].some((name) => normalize(name).includes(query)) ||
          normalize(a.tip).includes(query) || a.rewards.some((r) => matches(r, query))
        : a.act === act) &&
      (filter === '全部' ||
        (filter === '永久' && a.rewards.some((r) => r.type === '永久')) ||
        (filter === '到过' && c.visited.includes(a.name)) ||
        (filter === '待办' &&
          a.rewards.some(
            (r) => c.marks[r.key] === 'pending' || (c.visited.includes(a.name) && !c.marks[r.key]),
          ))),
  )
  const area = visible.includes(selected) ? selected : visible[0]
  const chapterNo = area?.act ?? act
  const items = maps.filter((a) => a.act === chapterNo).flatMap((a) => a.rewards)
  const entries: Item[] | undefined = query && area
    ? [...area.rewards].sort((a, b) => Number(matches(b, query)) - Number(matches(a, query)))
    : area?.rewards
  const list = useRef<HTMLDivElement>(null)
  const detail = useRef<HTMLElement>(null)
  useEffect(() => {
    const el = ref.current!
    el.showModal()
    return () => el.close()
  }, [])
  useEffect(() => {
    if (detail.current) detail.current.scrollTop = 0
    const node = list.current?.querySelector<HTMLButtonElement>('[aria-current="true"]')
    if (node && list.current) {
      const box = node.getBoundingClientRect(),
        frame = list.current.getBoundingClientRect()
      if (box.y < frame.y || box.bottom > frame.bottom) list.current.scrollTop += box.y - frame.y - 8
    }
  }, [area, act, filter, query, browsing])
  function choose(a: Area) {
    select(a)
    browse(false)
    if (matchMedia('(max-width: 670px)').matches) {
      requestAnimationFrame(() => detail.current?.focus())
    }
  }
  function go(a: Area) {
    mode('全部')
    chapter(a.act)
    search('')
    select(a)
  }
  function jump(key: string) {
    const a = byKey(key)
    if (a) go(a)
  }
  return (
    <dialog
      className="atlas"
      aria-label="剧情地图清单"
      ref={ref}
      onCancel={close}
      onClick={(e) => {
        if (e.target === ref.current) close()
      }}
    >
      <div className="atlas-shell" data-browse={browsing}>
        <div className="atlas-head row">
          <button className="browse-atlas" onClick={() => browse(!browsing)}>
            <MapPinned />{browsing ? '地图详情' : '选择地图'}<ChevronRight />
          </button>
          <div className="atlas-brand">
            <MapPinned />
            <h2>地图清单</h2>
            <span>国服 {data.version}</span>
          </div>
          <div className="atlas-tools">
            <ProfilePicker s={s} send={send} />
            <IconButton label="关闭地图清单" onClick={close}><X /></IconButton>
          </div>
        </div>
        <div className="atlas-body">
          <nav aria-label="选择地图">
            <div className="chapter-tabs">
              {chapters.map(({ act: n, label }) => (
                <button
                  key={n}
                  aria-pressed={!query && n === act}
                  onClick={() => go(maps.find((m) => m.act === n)!)}
                >
                  {label}
                </button>
              ))}
            </div>
            <label className="atlas-search">
              <Search />
              <input
                placeholder="搜所有章节的地图、奖励或首领"
                aria-label="搜索地图与奖励"
                value={text}
                onChange={(e) => {
                  search(e.target.value)
                  mode('全部')
                }}
              />
              {text && (
                <IconButton label="清空搜索" onClick={() => search('')}><X /></IconButton>
              )}
            </label>
            <div className="atlas-filters">
              {['全部', '永久', '到过', '待办'].map((f) => (
                <button key={f} aria-pressed={f === filter} onClick={() => mode(f)}>
                  {f}
                </button>
              ))}
            </div>
            <div className="zone-list" ref={list}>
              {visible.map((a) => {
                const finished = !!a.rewards.length && done(s, a.rewards) === a.rewards.length
                return (
                  <button key={a.name} aria-current={a === area} onClick={() => choose(a)}>
                    {finished ? <Check /> : c.visited.includes(a.name) ? <Compass /> : <Circle />}
                    <span>{a.name}</span>
                    <small>
                      {a.rewards.some((r) => c.marks[r.key] === 'pending')
                        ? '未领'
                        : finished
                          ? '已完成'
                          : a.rewards.some((r) => r.type === '永久')
                            ? '永久'
                            : a.rewards[0]?.type || a.kind}
                    </small>
                  </button>
                )
              })}
              {!visible.length && <p>没有符合条件的地图</p>}
            </div>
          </nav>
          <section className="zone-detail" ref={detail} tabIndex={-1}>
            {area ? (
              <>
                <div className="row subtitle">
                  <span>
                    第 {area.act} 章　/　{area.kind}
                  </span>
                  <span>
                    {area === current(s)
                      ? s.sensing.restored ? '本次登录 · 清单已恢复' : s.sensing.historical
                        ? '监听前的记录'
                        : '最近进入'
                      : c.visited.includes(area.name)
                        ? '本局到过'
                        : '本局暂无进入记录'}
                  </span>
                </div>
                <h1>{area.name}</h1>
                <div className="atlas-tip">
                  <BookOpen />
                  <div>
                    <b>{area.quiet ? '这张图暂无特别需要留意的内容' : area.rewards.length ? '容易错过' : '路线提示'}</b>
                    <p>{area.tip}</p>
                  </div>
                </div>
                {entries?.map((r) => (
                  <section className="entry-detail" key={r.key}>
                    <div className="row">
                      <h3>{r.title}</h3>
                      <small data-priority={r.priority}>{r.priority} · {r.type}</small>
                    </div>
                    <strong>{r.value}</strong>
                    {r.linked?.length ? (
                      <div className="prereq">
                        {r.linked.map((k) => (
                          <button key={k} onClick={() => jump(k)}>
                            {c.marks[k] === 'done' ? <Check /> : <Circle />}
                            {r.key === 'vows' ? byKey(k)?.name + '的遗物' : rewards.find((item) => item.key === k)?.title}
                            <ChevronRight />
                          </button>
                        ))}
                      </div>
                    ) : null}
                    <LinkedReward item={r} jump={jump} />
                    <details className="walkthrough">
                      <summary>查看领取步骤</summary>
                      <p>{r.answer}</p>
                    </details>
                    <Status r={r} s={s} send={send} />
                    <div className="row">
                      <button
                        className="route"
                        disabled={outdated}
                        onClick={() => {
                          send('clue', r.key)
                          close()
                        }}
                      >
                        <Sparkles />
                        让篝火引导我
                      </button>
                      <Reference page={r.source} title="核对奖励" />
                    </div>
                  </section>
                ))}
                {!area.rewards.some((r) => r.type === '永久') && (
                  <p className="no-bonus">
                    这张图没有查到独立的常规永久属性或天赋奖励。
                    {['条件', '赛季'].includes(area.kind) ? '仅在对应任务开放时参考。' : ''}
                  </p>
                )}
                <div className="source-list">
                  <span>PoE2DB 简中 · {data.verified}</span>
                  <Reference page={area.slug} title="区域资料" />
                  <Reference
                    page={area.kind === '赛季' ? 'Varric' : 'Act_' + area.act}
                    title={area.kind === '赛季' ? '瓦瑞克记录' : '章节路线'}
                  />
                </div>
              </>
            ) : (
              <div className="atlas-empty">
                <Compass />
                <h3>{filter === '待办' ? '本章暂时没有待办' : '没找到这张图'}</h3>
                <p>到过但未勾选的项目与你标记还没领的项目会列入待办。历史日志不计入本局。</p>
                <button onClick={() => go(initial)}>返回全部地图</button>
              </div>
            )}
          </section>
        </div>
        <div className="atlas-bottom row">
          {outdated ? <span className="warning">{oldCoreHint}</span> : (
            <div className="chapter-progress">
              <span>第 {chapterNo} 章</span>
              <RewardProgress s={s} items={items} />
              {c.saveError && <span className="warning">保存失败 · 仅本局有效</span>}
            </div>
          )}
          <label title="开启后只在回城时询问本局去过的永久奖励，明确标记未领的事项仍会提醒。">
            <input
              type="checkbox"
              disabled={outdated}
              checked={c.autoCheck}
              onChange={(e) => send('auto_check', e.target.checked ? 'on' : 'off')}
            />{' '}
            回城核对可能遗漏的奖励
          </label>
        </div>
      </div>
    </dialog>
  )
}

function LinkedReward({ item, jump }: { item: Item; jump: (key: string) => void }) {
  const parent = parentOf(item.key)
  if (!parent) return null
  return (
    <button className="route" onClick={() => jump(parent.key)}>
      查看{byKey(parent.key)?.name}的最终奖励 <ChevronRight />
    </button>
  )
}
