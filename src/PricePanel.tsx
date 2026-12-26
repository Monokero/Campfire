import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Check, ChevronDown, ClipboardPaste, Coins, Copy, ExternalLink, GripHorizontal, Layers, Pin, RefreshCcw, RotateCcw, SlidersHorizontal, X } from 'lucide-react'
import { Dialog, IconButton } from './Controls'
import {
  currencyQuote, formatConditions, parseItem, summarizeListings, unitName,
  type CurrencyBoard, type PriceFilter, type PriceItem, type Unit,
} from './price'
import './price.css'

export const priceWindow = (window as Window & {
  __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label?: string } } }
}).__TAURI_INTERNALS__?.metadata?.currentWindow?.label === 'price'

type Shortcut = 'normal' | 'shift' | 'off'
type Capture = { status: 'item'; text: string } | { status: 'waiting' | 'manual' | 'expired' | 'retry' }
type Parsed = { item?: PriceItem; error?: string }
const hotkeys = { normal: 'Ctrl+D', shift: 'Ctrl+Shift+D', off: '关闭' }
const units = Object.keys(unitName) as Unit[]
const money = (value: number | null) => value === null ? '—' :
  value.toLocaleString('zh-CN', { maximumSignificantDigits: 7 })

function parse(text: string): Parsed {
  try { return { item: parseItem(text) } }
  catch (e) { return { error: e instanceof Error ? e.message : '请重新复制一件物品。' } }
}

function Market({ name, kind, conditions }: { name?: string; kind?: string; conditions?: string }) {
  const [notice, warn] = useState('')
  const [manual, setManual] = useState('')
  const [copied, mark] = useState('')
  useEffect(() => { mark(''); setManual(''); warn('') }, [name, conditions])
  useEffect(() => {
    if (!copied) return
    const t = setTimeout(() => mark(''), 1800)
    return () => clearTimeout(t)
  }, [copied])
  async function copy(value: string, id: string) {
    warn('')
    try {
      await navigator.clipboard.writeText(value)
      mark(id)
      setManual('')
    } catch { setManual(value) }
  }
  return (
    <div className="price-market">
      <div className="row">
        {name && <button onClick={() => void copy(name, 'name')} title={name}>
          {copied === 'name' ? <Check /> : <Copy />}{copied === 'name' ? '已复制' : '复制' + kind}
        </button>}
        {conditions && <button onClick={() => void copy(conditions, 'filters')} title="复制人读对照表，需在市集手动填写">
          {copied === 'filters' ? <Check /> : <SlidersHorizontal />}{copied === 'filters' ? '已复制' : '复制条件'}
        </button>}
        <button className="primary" onClick={() => void invoke('open_market').catch(() => warn('请手动打开 poe.game.qq.com/trade2/search/poe2'))}>
          国服市集<ExternalLink />
        </button>
      </div>
      {manual && <label>点选后按 Ctrl+C 复制<textarea value={manual} readOnly onFocus={e => e.target.select()} /></label>}
      {notice && <p className="price-warn">{notice}</p>}
    </div>
  )
}

function Samples({ value, change }: { value: string; change: (text: string) => void }) {
  const summary = summarizeListings(value)
  return (
    <details className="price-samples">
      <summary><Layers />对比市集挂价<span>{summary.groups.length ? '按币种分组' : '手动录入'}</span><ChevronDown /></summary>
      <p>按相同条件找同区、同赛季的即刻购买挂单。每行填一件的价格，修改条件会清空样本。</p>
      <textarea rows={3} aria-label="挂价样本" maxLength={8192} placeholder={'25 崇高石\n30e\n1.5 神圣石'} value={value} onChange={e => change(e.target.value)} />
      {summary.groups.map(g => (
        <div className="price-sample" key={g.unit}>
          <b>{unitName[g.unit]} · {g.count} 件</b>
          <span>{g.count < 3 ? '样本偏少' : '中位 ' + money(g.median)}</span>
          <span>{money(g.min)}{g.min !== g.max && ' – ' + money(g.max)}</span>
        </div>
      ))}
      {!!summary.ignored && <p className="price-warn">{summary.ignored} 行未识别，未计入。</p>}
      {!!summary.groups.length && <small>仅统计本次填写的挂价，非成交记录。</small>}
    </details>
  )
}

function filterName(f: PriceFilter) {
  if (f.group === '基础' || f.group === '面板' || f.group === '综合' || f.label === '获得技能')
    return f.label.replace(' #%', '') + ' · ' + f.display
  return (f.group === '词缀' ? '' : f.group + ' · ') + f.display
}

function Equipment({ item }: { item: PriceItem }) {
  const [filters, set] = useState(item.filters)
  const [samples, setSamples] = useState('')
  const [expanded, expand] = useState(true)
  const [all, showAll] = useState(false)
  const selected = filters.filter(f => f.selected)
  const visible = all ? filters : selected
  const legend = filters.find(f => f.label === '传奇名称')
  const base = filters.find(f => f.label === '基底')
  let conditions = '', error = ''
  try { conditions = formatConditions({ ...item, filters }) }
  catch (e) { error = e instanceof Error ? e.message : '请检查比价条件。' }
  function apply(next: PriceFilter[]) { set(next); setSamples('') }
  function change(id: string, patch: Partial<PriceFilter>) {
    apply(filters.map(f => f.id === id ? { ...f, ...patch } : f))
  }
  return (
    <>
      <div className="price-body">
        <div className="price-title">
          <strong>{item.name}</strong>
          <span>{[item.rarity, item.category, item.name === item.base ? '' : item.base].filter(Boolean).join(' · ')}</span>
        </div>
        {item.warnings.map(w => <p key={w} className="price-warn">{w}</p>)}
        <div className="price-tip">装备需在国服市集手动对照。确认赛季和交易区，再填下方条件。</div>
        <Samples value={samples} change={setSamples} />
        <div className="row price-filters">
          <button aria-expanded={expanded} onClick={() => expand(!expanded)}>
            <ChevronDown />比价条件 <b>{selected.length}/{filters.length}</b>
          </button>
          <IconButton label="恢复推荐条件" onClick={() => { apply(item.filters); expand(true); showAll(false) }}><RotateCcw /></IconButton>
        </div>
        {expanded && <>
          <div className="price-line price-legend"><span>勾选属性 · 可调整数值</span><span>最低</span><span>最高</span></div>
          {visible.map(f => {
            const text = filterName(f)
            return <div key={f.id} className={'price-line' + (f.selected ? ' chosen' : '')}>
              <label className={f.numeric ? '' : 'full'}>
                <input type="checkbox" checked={f.selected} onChange={e => change(f.id, {selected:e.target.checked})} />
                <span>{text}</span>
              </label>
              {f.numeric && (['min','max'] as const).map(bound => (
                <input type="number" key={bound} aria-label={text + (bound === 'min' ? ' 最低' : ' 最高')} step="any" placeholder="不限"
                  value={f[bound] ?? ''} onChange={e => change(f.id, {selected:true,[bound]:e.target.value === '' ? null : e.target.valueAsNumber})} />
              ))}
            </div>
          })}
          {filters.length > selected.length && <button className="price-more" onClick={() => showAll(!all)}>
            {all ? '仅看已选' : '查看其余 ' + (filters.length-selected.length) + ' 项'}
          </button>}
        </>}
        {error && <p role="alert" className="price-warn">{error}</p>}
      </div>
      <Market name={legend?.display || base?.display || item.name} kind={legend ? '传奇名' : base ? '基底' : '名称'} conditions={conditions} />
    </>
  )
}

function Currency({ item }: { item?: PriceItem }) {
  const [board, update] = useState<CurrencyBoard>()
  const [busy, spin] = useState(false)
  const [error, warn] = useState('')
  const [name, select] = useState(item?.name || '')
  const [amount, count] = useState(String(item?.quantity ?? 1))
  const [target, setTarget] = useState<Unit | ''>('')
  const [now, tick] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => tick(Date.now()), 30_000)
    return () => clearInterval(timer)
  }, [])
  async function load() {
    if (busy) return
    spin(true)
    warn('')
    try {
      const value = await invoke<CurrencyBoard>('currency_board')
      tick(Date.now())
      update(value)
    } catch (e) { update(undefined); warn(typeof e === 'string' ? e : '暂时无法获取当季行情。') }
    finally { spin(false) }
  }
  const quote = board && name.trim() ? currencyQuote(board, name.trim(), Number(amount), target || undefined, now) : null
  return <>
    <div className="price-body">
      <div className="price-currency">
        <label>通货<input list="price-options" value={name} maxLength={80} onChange={e => select(e.target.value)} placeholder="输入通货名" /></label>
        <datalist id="price-options">
          {board ? board.rows.map((r, i) => <option key={i} value={r.name} />) : units.map(u => <option key={u} value={unitName[u]} />)}
        </datalist>
        <label>数量<input type="number" min={1} max={1000000} value={amount} onChange={e => count(e.target.value)} /></label>
        <label>计价<select value={target} onChange={e => setTarget(e.target.value as Unit | '')}>
          <option value="">原币</option>{units.map(u => <option value={u} key={u}>{unitName[u]}</option>)}
        </select></label>
      </div>
      {item?.name === name && item.warnings.map(w => <p className="price-warn" key={w}>{w}</p>)}
      <div className="row price-load">
        <span>国服当季 · OCR 挂单参考</span>
        <button className={board ? '' : 'primary'} disabled={busy} onClick={load}><RefreshCcw />{busy ? '获取中…' : board ? '刷新行情' : '获取行情'}</button>
      </div>
      {!board && <p>点击后向 poecurrency.top 获取整张行情表。只在本机查找与换算，不发送物品或角色信息。</p>}
      {error && <p className="price-warn" role="alert">{error}</p>}
      {board && <>
        {quote ? <>
          <div className="price-quotes">
            <div>买入花费<b>{money(quote.buy)}</b>{unitName[quote.unit]}</div>
            <div>卖出可得<b>{money(quote.sell)}</b>{unitName[quote.unit]}</div>
          </div>
          {quote.warnings.map(w => <p key={w} className="price-warn">{w}</p>)}
          {quote.at && <small>采集于 {quote.at}（北京时间）{board.cached ? ' · 缓存' : ''}</small>}
        </> : <p>在上方输入或选择要查询的通货。</p>}
        <small>来源赛季 · {board.season}</small>
      </>}
      <small>POE Currency Watch · poecurrency.top · 个人非商业使用</small>
      <small>获取后在本窗口缓存 1 小时。按相同单价折算总量，不保证挂单数量或成交，请在游戏内核对。</small>
    </div>
    <Market name={name.trim()} kind="名称" />
  </>
}

function Panel({ capture }: { capture?: Capture }) {
  const [key, choose] = useState<Shortcut>('normal')
  const [notice, warn] = useState('')
  const [raw, edit] = useState('')
  const [result, set] = useState<Parsed>(() => capture?.status === 'item' ? parse(capture.text) : {})
  const [currency, mode] = useState(result.item?.kind === 'currency')
  const [revision, displace] = useState(0)
  const input = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    invoke<Shortcut>('price_prefs').then(choose).catch(() => warn('暂时无法读取游戏快捷键。'))
  }, [])
  async function shortcut(value: Shortcut) {
    try { choose(await invoke<Shortcut>('price_prefs', { value })); warn('') }
    catch { warn('快捷键未能保存，请重试。') }
  }
  function submit(text: string) {
    const next = text ? parse(text) : {}
    set(next)
    mode(next.item?.kind === 'currency')
    displace(n => n+1)
    edit('')
  }
  const waiting = capture?.status === 'waiting' && !revision
  const miss = !revision && (capture?.status === 'retry' || capture?.status === 'expired')
  const item = result.item
  useEffect(() => {
    if (priceWindow) void invoke('expand_price', {full: !!item || currency || !!raw})
  }, [!!item, currency, !!raw, capture?.status])
  return (
    <div className="price-panel" onPaste={e => {
      const text = e.clipboardData.getData('text/plain')
      if (e.target === input.current || /^(\s*物品(?:类别|类型|分类|种类)|\s*稀\s*有\s*度)\s*[:：]/.test(text)) {
        e.preventDefault()
        submit(text)
      }
    }}>
      <div className="price-nav">
        <button aria-pressed={!currency} onClick={() => mode(false)}>物品查价</button>
        <button aria-pressed={currency} onClick={() => mode(true)}>通货行情</button>
        {item ? <IconButton label="换一件" tip="换一件 · 可直接粘贴" onClick={() => submit('')}><ClipboardPaste /></IconButton> :
          <select aria-label="游戏查价快捷键" title="快捷键冲突时可更换或关闭" value={key}
            onChange={e => void shortcut(e.target.value as Shortcut)}>
            {(Object.keys(hotkeys) as Shortcut[]).map(k => <option value={k} key={k}>{k === 'off' ? '快捷键关闭' : hotkeys[k]}</option>)}
          </select>}
      </div>
      {notice && <p className="price-warn">{notice}</p>}
      {item?.kind === 'equipment' && <div hidden={currency} className="price-sheet">
        <Equipment key={revision} item={item} />
      </div>}
      {currency ? <Currency key={revision} item={item?.kind === 'currency' ? item : undefined} />
        : item?.kind === 'equipment' ? null
        : <div className="price-body price-entry">
          {waiting ? <div className="price-guide" role="status">
            <b>鼠标停在物品上，按 Ctrl+C</b>
            <span>8 秒内复制一次。Ctrl+Alt+C 可保留详细词缀。</span>
          </div> : <div className="price-guide">
            <b>{key === 'off' ? '把物品信息粘贴到下方' : '游戏中按 ' + hotkeys[key] + '，再按 Ctrl+C'}</b>
            <span>鼠标停在物品上。想看词缀等阶，可用 Ctrl+Alt+C 复制。</span>
          </div>}
          {miss && <p className="price-warn">{capture.status === 'expired' ? '已超时。' : '未能确认新的游戏物品。'}请重新查价，或手动粘贴。</p>}
          {result.error && <p className="price-warn" role="alert">{result.error}</p>}
          <textarea ref={input} rows={4} value={raw} aria-label="粘贴物品信息" maxLength={32768} spellCheck={false}
            placeholder="也可在此按 Ctrl+V，粘贴一件国服物品" onChange={e => edit(e.target.value)} />
          {raw.trim() && <button className="primary" onClick={() => submit(raw)}>识别物品</button>}
          <small>仅在本机识别，不保存物品、不发送给 AI。快捷键仅在游戏前台生效，冲突时可在右上角更换或关闭。</small>
        </div>}
    </div>
  )
}

export function PriceDialog({close}: {close: () => void}) {
  return <Dialog title="快速查价" icon={<Coins />} headerAction={<span className="price-realm">降临 · 国服</span>} close={close}>
    <Panel />
  </Dialog>
}

export function PricePopup() {
  const [event, update] = useState<{id:number; msg?:Capture}>({id:0})
  const [pinned, pin] = useState(false)
  useEffect(() => {
    let dead = false
    let timer: ReturnType<typeof setTimeout>
    const poll = async () => {
      try {
        const msg = await invoke<Capture | null>('price_next')
        if (!dead && msg) update(prev => ({
          id: prev.id + (msg.status === 'manual' && prev.msg?.status === 'waiting' ? 0 : 1), msg,
        }))
      } finally { if (!dead) timer = setTimeout(poll, 80) }
    }
    const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') void invoke('close_price') }
    document.addEventListener('keydown', escape)
    void poll()
    return () => { dead = true; clearTimeout(timer); document.removeEventListener('keydown', escape) }
  }, [])
  return <div className="price-popup">
    <div className="price-heading">
      <div onMouseDown={e => { if (e.button === 0) void invoke('move_price') }}>
        <GripHorizontal /><Coins />快速查价<span className="price-realm">降临 · 国服</span>
      </div>
      <IconButton label="跨窗口保留查价" tip={pinned ? '取消固定，离开游戏时自动隐藏' : '核对市集时保持可见'}
        aria-pressed={pinned} onClick={() => void invoke<boolean>('pin_price', {pinned:!pinned}).then(pin)}><Pin /></IconButton>
      <IconButton label="关闭快速查价" onClick={() => void invoke('close_price')}><X /></IconButton>
    </div>
    <Panel key={event.id} capture={event.msg} />
  </div>
}
