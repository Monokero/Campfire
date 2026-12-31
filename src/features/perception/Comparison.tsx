import { useState } from 'react'
import { ArrowRightLeft, Check, ChevronDown, MessageCircle, Pin, X } from 'lucide-react'
import { IconButton } from '../../Controls'
import { compare, defaults, sameBase, type Card } from './equipment'

export type Deck = { worn?: Card; candidates: Card[]; chosen?: number }
export const emptyDeck: Deck = { candidates: [] }
export function selectedCard(deck: Deck) { return deck.candidates.find(c => c.id === deck.chosen) }
export function remove(deck: Deck, id: number): Deck {
  const candidates = deck.candidates.filter(c => c.id !== id)
  return {
    worn: deck.worn?.id === id ? undefined : deck.worn,
    candidates,
    chosen: deck.chosen === id ? candidates[0]?.id : deck.chosen,
  }
}

function Slot({ card, worn, discard }: { card?: Card; worn?: boolean; discard: (id: number) => void }) {
  const slot = worn ? '现穿' : '候选'
  return <div className="perception-slot">
    <div>
      <small>{slot}</small>
      {card && <IconButton label={'移除' + slot + '装备'} onClick={() => discard(card.id)}><X /></IconButton>}
    </div>
    {card ? <>
      <strong>{card.name}</strong>
      <small>{card.rarity} · {card.knownBase ? card.base : card.category || '基底待核对'}</small>
    </> : <small>{worn ? '还没指定' : '粘贴新装备来比较'}</small>}
  </div>
}

type Props = {
  deck: Deck
  change: (next: Deck) => void
  discard: (id: number) => void
  selected: string[]
  select: (lines: string[]) => void
  hasDraft?: boolean
  asking: (lines: string[]) => void
  pin: (lines: string[]) => void
  busy: boolean
}

export function Comparison({ deck, change, discard, selected, select, hasDraft, asking, pin, busy }: Props) {
  const [expand, showAll] = useState(false)
  const { worn, candidates } = deck
  const candidate = selectedCard(deck)
  const rows = compare(worn, candidate)
  const lines = selected.length ? selected : worn && candidate
    ? rows.filter(row => row.line.length <= 72).slice(0, 3).map(r => r.line)
    : defaults((candidate || worn)!)
  const comparing = !!(worn && candidate)
  const warnings = new Set([...(worn?.warnings ?? []), ...(candidate?.warnings ?? [])])
  if (worn && candidate && !sameBase(worn, candidate)) warnings.add('基底不同或待核对，只并列显示。')
  if (comparing && rows.some(r => !r.worn || !r.candidate)) warnings.add('“—” 表示未见该项，不按 0 计算。')
  if (rows.some(row => row.worn?.includes('、') || row.candidate?.includes('、'))) warnings.add('重复词缀分别列出，不合并计算。')
  return <div className="perception-comparison">
    <div className="perception-navigation">
      <div className="perception-tabs" role="group" aria-label="切换候选装备">
        {candidates.map((item, i) => <button key={item.id} type="button" aria-label={'候选 ' + (i + 1) + ' ' + item.name}
          aria-pressed={item.id === deck.chosen} onClick={() => change({ ...deck, chosen: item.id })}>
          {i === 0 ? '候选 1' : i + 1}
        </button>)}
      </div>
      {candidate && <button type="button" className="text-button" onClick={() => {
        const others = candidates.filter(c => c.id !== candidate.id)
        const next = worn ? [worn, ...others] : others
        change({ worn: candidate, candidates: next, chosen: next[0]?.id })
      }}><ArrowRightLeft />设为现穿</button>}
    </div>
    <div className="perception-slots">
      <Slot card={worn} worn discard={discard} /><Slot card={candidate} discard={discard} />
    </div>
    {Array.from(warnings, line => <small key={line}>{line}</small>)}
    <div className="perception-rows" role="group" aria-label="比较装备属性">
      {comparing && <small className="perception-columns"><span>属性</span><span>现穿</span><span>候选</span></small>}
      {(expand ? rows : rows.slice(0, 3)).map(row => {
        const checked = selected.includes(row.line)
        return <button key={row.key} type="button" aria-pressed={checked} aria-label={'选择属性 ' + row.line}
          disabled={busy || row.line.length > 72 || (!checked && selected.length >= 3)}
          onClick={() => select(checked ? selected.filter(s => s !== row.line) : [...selected, row.line])}>
          <span className="perception-check">{checked && <Check />}</span>
          <span>{row.title}</span>
          {comparing && <span>{row.worn ?? '—'}</span>}
          <span>{candidate ? row.candidate ?? '—' : row.worn}{row.diff && <small>{row.diff}</small>}</span>
        </button>
      })}
    </div>
    <div className="perception-navigation">
      <small>{selected.length ? '已选 ' + selected.length + ' / 3 条' : '点选属性，最多 3 条'}</small>
      {rows.length > 3 && <button type="button" className="text-button" aria-expanded={expand}
        onClick={() => showAll(!expand)}>{expand ? '收起' : '全部 ' + rows.length + ' 项'}<ChevronDown /></button>}
    </div>
    <div className="perception-actions">
      <button type="button" disabled={busy || !lines.length} onClick={() => pin(lines)}>
        <Pin />{selected.length || !lines.length ? '贴出所选' : '贴出前 ' + lines.length + ' 条'}
      </button>
      <button type="button" className="primary" disabled={busy || hasDraft || !lines.length}
        onClick={() => asking(lines)}><MessageCircle />用于提问</button>
    </div>
    <small>{hasDraft ? '输入框已有草稿。请处理后再添加装备信息。' :
      !lines.length ? '缺少可直接核对的数值，请先选择想看的属性。' :
        '只填入提问草稿，核对后由你发送。未选时使用前 3 条可用属性。'}</small>
  </div>
}
