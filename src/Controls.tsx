import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type ReactNode,
} from 'react'
import { createPortal } from 'react-dom'
import { X } from 'lucide-react'

type IconProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'title'> & {
  label: string
  tip?: string
}

export function IconButton({ label, tip, className = '', children, ...attrs }: IconProps) {
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null)
  const id = useId()
  return (
    <button
      type="button"
      className={'icon-button ' + className}
      aria-label={label}
      aria-describedby={anchor && tip ? id : undefined}
      onPointerEnter={(e) => setAnchor(e.currentTarget)}
      onPointerLeave={() => setAnchor(null)}
      onPointerDown={() => setAnchor(null)}
      onFocus={(e) => {
        if (e.currentTarget.matches(':focus-visible')) setAnchor(e.currentTarget)
      }}
      onBlur={() => setAnchor(null)}
      onKeyDown={() => setAnchor(null)}
      {...attrs}
    >
      {children}
      {anchor && (
        <ButtonTip anchor={anchor} id={id} text={tip || label} onHide={setAnchor} />
      )}
    </button>
  )
}

// Render in the active top layer so neither scrolling sidebars nor modal dialogs clip the hint.
function ButtonTip({ anchor, id, text, onHide }: {
  anchor: HTMLButtonElement
  id: string
  text: string
  onHide: (value: null) => void
}) {
  const el = useRef<HTMLSpanElement>(null)
  useLayoutEffect(() => {
    const node = el.current!
    const box = anchor.getBoundingClientRect()
    const { width, height } = node.getBoundingClientRect()
    const x = Math.max(8, Math.min(innerWidth - width - 8, box.left + (box.width - width) / 2))
    const y = box.bottom + height + 16 <= innerHeight ? box.bottom + 8 : box.top - height - 8
    node.style.left = Math.round(x) + 'px'
    node.style.top = Math.round(y) + 'px'
  }, [anchor, text])
  useEffect(() => {
    const hide = () => onHide(null)
    const dismiss = (e: KeyboardEvent) => { if (e.key === 'Escape') hide() }
    const moved = (e: Event) => { if (e.target instanceof Node && !anchor.contains(e.target)) hide() }
    // A pointer hover can replace a keyboard tip while focus stays on
    // the previous button. Keep only the most recent hint in the dialog.
    window.addEventListener('pointerover', moved, true)
    window.addEventListener('focusin', moved, true)
    window.addEventListener('scroll', hide, true)
    window.addEventListener('resize', hide)
    window.addEventListener('blur', hide)
    window.addEventListener('keydown', dismiss)
    return () => {
      window.removeEventListener('pointerover', moved, true)
      window.removeEventListener('focusin', moved, true)
      window.removeEventListener('scroll', hide, true)
      window.removeEventListener('resize', hide)
      window.removeEventListener('blur', hide)
      window.removeEventListener('keydown', dismiss)
    }
  }, [anchor, onHide])
  return createPortal(
    <span ref={el} className="button-tip" id={id} role="tooltip">{text}</span>,
    anchor.closest('dialog') || document.body,
  )
}

export function Dialog({ title, icon, headerAction, close, children }: {
  title: string
  icon?: ReactNode
  headerAction?: ReactNode
  close: () => void
  children: ReactNode
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const id = useId()
  useLayoutEffect(() => {
    const node = ref.current!
    node.showModal()
    return () => node.close()
  }, [])
  return (
    <dialog
      ref={ref}
      className="panel-dialog"
      aria-labelledby={id}
      onCancel={(event) => {
        // Escape in a nested dialog closes just the topmost layer.
        if (event.target === event.currentTarget) close()
      }}
      onClick={(event) => {
        if (event.target === event.currentTarget) close()
      }}
    >
      <div className="dialog-content">
        <div className="row dialog-head">
          <h2 id={id}>{icon}{title}</h2>
          {headerAction}
          <IconButton label={title.endsWith('？') ? '关闭确认窗口' : '关闭' + title} onClick={close}><X /></IconButton>
        </div>
        {children}
      </div>
    </dialog>
  )
}
