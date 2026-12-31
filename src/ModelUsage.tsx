import { useState } from 'react'
import { ChartNoAxesColumn } from 'lucide-react'
import { Dialog } from './Controls'
import type { Counts, ModelUsage, Usage } from './api'

const labels = { all: '全部模型', deepseek: 'DeepSeek', ollama: 'Ollama' }
const format = new Intl.NumberFormat('zh-CN').format

function add(a: Counts, b: Counts): Counts {
  return {
    success: a.success + b.success,
    failed: a.failed + b.failed,
    incomplete: a.incomplete + b.incomplete,
    missing: a.missing + b.missing,
    unknown: a.unknown + b.unknown,
    input: a.input + b.input,
    output: a.output + b.output,
    total: a.total + b.total,
  }
}

// Both providers share the daemon's local calendar snapshot, even across midnight.
function combined({ deepseek, ollama }: Usage): ModelUsage {
  return {
    total: add(deepseek.total, ollama.total),
    days: deepseek.days.map(({ date, ...row }, index) => ({ date, ...add(row, ollama.days[index]) })),
  }
}

function UsageRow({ value, today, date, peak }: { value: Counts; today?: boolean; date?: string; peak?: number }) {
  const attempts = value.success + value.failed
  const tokens = (n: number) => attempts > value.missing ? format(n) : '—'
  return (
    <tr className={!date ? 'overall' : today ? 'today' : attempts ? '' : 'unused'}>
      <th scope="row">
        {date ? <time dateTime={date} title={date}>
          {date.slice(5).replace('-', '/')}{today && <span>今天</span>}
        </time> : '累计'}
      </th>
      <td title={'成功 ' + format(value.success) + ' 次，其中 ' + format(value.unknown) + ' 次用量缺失'}>
        {format(attempts)}
      </td>
      <td className={value.failed ? 'loss' : ''}>{attempts ? format(value.failed) : '—'}</td>
      <td className={value.missing ? 'loss' : ''}>{attempts ? format(value.missing) : '—'}</td>
      <td>{tokens(value.input)}</td>
      <td>{tokens(value.output)}</td>
      <td>
        {tokens(value.total)}
        {!!peak && !!value.total && <span className="usage-bar" aria-hidden="true"
          style={{ width: value.total / peak * 100 + '%' }} />}
      </td>
    </tr>
  )
}

export function UsageDialog({ usage, close }: { usage: Usage; close: () => void }) {
  const [filter, select] = useState<keyof typeof labels>('all')
  const all = combined(usage)
  const { total, days } = filter === 'all' ? all : usage[filter]
  const peak = Math.max(...days.map(day => day.total))
  const wide = all.total.total >= 1e9 || all.total.success + all.total.failed >= 1e6
  return (
    <Dialog title="模型用量" icon={<ChartNoAxesColumn />} close={close}>
      <section className={'usage-report' + (wide ? ' wide' : '')}>
        <div className="model-choice" role="group" aria-label="按模型查看用量">
          {(Object.keys(labels) as (keyof typeof labels)[]).map(id =>
            <button key={id} aria-pressed={filter === id} onClick={() => select(id)}>{labels[id]}</button>)}
        </div>
        <div className="row usage-caption">
          <strong>累计与最近 7 天</strong>
          <span>请求按次 · 输入、输出及合计按 Token</span>
        </div>
        <table aria-label="模型用量统计">
          <thead>
            <tr>
              <th scope="col">本地日期</th>
              <th scope="col">请求</th>
              <th scope="col">失败</th>
              <th scope="col">用量缺失</th>
              <th scope="col">输入</th>
              <th scope="col">输出</th>
              <th scope="col">合计</th>
            </tr>
          </thead>
          <tbody>
            <UsageRow value={total} />
            {days.map((day, index) => <UsageRow key={day.date} date={day.date} today={index === 0} value={day} peak={peak} />)}
          </tbody>
        </table>
        <div className="usage-notes" role="status">
          {usage.saveError && <p className="warning">本机用量记录读写失败，统计可能不完整。请检查数据目录权限。</p>}
          {!usage.saveError && !total.success && !total.failed && <p>还没有记录。自由问答或顾问分析后，这里会显示用量。</p>}
          {!!total.incomplete && <p>累计失败中有 {format(total.incomplete)} 次回答不完整。</p>}
          <p>含本机自由问答与顾问分析。顾问发出请求后中断计未完成。检索次数见「图文顾问 → 查攻略」。</p>
          <p>失败与用量缺失可能重叠。仅汇总已知 Token，未统计仍可能收费，以平台账单为准。</p>
        </div>
      </section>
    </Dialog>
  )
}
