// Original landscape. Stable seed keeps the silhouettes still during status refreshes.
import { memo } from 'react'
function trees(start: number, end: number, base: number, slope: number, seed: number, count: number) {
  let x = seed
  const random = () => {
    x = (x * 16807) % 2147483647
    return x / 2147483647
  }
  return Array.from({ length: count }, (_, i) => {
    const k = (i + random()) / count
    const h = (21 + random() * 65) * (0.4 + Math.abs(k - 0.5)) * (seed === 21 ? 0.62 : 1)
    return (
      <use
        href="#pine"
        key={i}
        transform={
          'translate(' +
          (start + (end - start) * k) +
          ' ' +
          (base + slope * k) +
          ') scale(' +
          h / 100 +
          ')'
        }
      />
    )
  })
}
function Scene({ town }: { town: boolean }) {
  return (
    <svg viewBox="0 0 810 180" aria-hidden="true" className="scene">
      <defs>
        <linearGradient id="sky" x1="0" y1="0" x2=".12" y2="1">
          <stop stopColor="#17222e" />
          <stop offset=".5" stopColor={town ? '#705551' : '#344557'} />
          <stop offset="1" stopColor="#d88b5a" />
        </linearGradient>
        <linearGradient id="fade">
          <stop stopColor="#161b20" stopOpacity=".96" />
          <stop offset=".44" stopColor="#171e25" stopOpacity=".65" />
          <stop offset=".73" stopColor="#15191e" stopOpacity="0" />
        </linearGradient>
        <radialGradient id="heat">
          <stop stopColor="#ffb352" stopOpacity=".88" />
          <stop offset=".4" stopColor="#fa752b" stopOpacity=".32" />
          <stop offset="1" stopColor="#fa752b" stopOpacity="0" />
        </radialGradient>
        <g id="pine">
          <path d="M0-100L-9-69L-5-71L-14-49L-8-51L-20-24L-10-28L-23-5L-2-9L-2 0H2L2-9L23-5L11-28L18-25L7-52L14-49L5-72L9-70Z" />
        </g>
      </defs>
      <path fill="url(#sky)" d="M0 0H810V180H0Z" />
      <circle fill="#ffe1b3" cx="539" cy="58" r="29" />
      <path
        d="M0 105L143 40L241 103L323 35L368 76L403 56L423 69L460 34L482 56L500 60L524 84L551 74L568 82L609 45L649 90L700 67L730 78L805 14L810 18V180H0Z"
        fill="#475361"
      />
      <path
        d="M460 34L482 56L500 60L510 71L483 62L462 48L450 55Z M323 35L365 74L339 62L324 49L311 52Z"
        fill="#c89d83"
        opacity=".6"
      />
      <path
        d="M0 120L254 70L295 93L338 83L419 110L451 99L502 115L566 96L626 72L700 88L810 51V180H0Z"
        fill="#2d3b48"
      />
      <g fill="#23323c">
        {trees(216, 500, 99, 38, 21, 56)}
        {trees(482, 715, 134, -49, 21, 45)}
      </g>
      <path fill="#1f2c35" d="M0 106L205 93L490 132L700 80L810 58V180H0Z" />
      <g fill="#142027">
        {trees(304, 462, 128, 30, 7, 25)}
        {trees(571, 716, 137, -52, 9, 21)}
        {trees(700, 820, 90, -26, 19, 28)}
        <use href="#pine" transform="translate(639 133) scale(1.24)" />
      </g>
      <path fill="#11191e" d="M0 117Q278 108 425 139T579 133L700 94L810 62V180H0Z" />
      <path fill="#11191e" d="M414 146L452 96L498 148Z" />
      <path fill="#543c32" d="M452 96L494 116L512 145L480 142Z" />
      <path fill="#a66139" d="M453 102L478 143L456 140Z" />
      <ellipse fill="url(#heat)" cx="534" cy="144" rx="70" ry="42" />
      <path
        stroke="#e78f4b"
        strokeWidth="4"
        strokeLinecap="round"
        d="M520 144L548 149M520 149L548 144"
      />
      <path
        fill="#ff8038"
        d="M529 144Q517 136 531 124Q532 129 535 129Q540 125 537 113Q559 136 539 144Z"
      />
      <path fill="#ffe89e" d="M530 144Q524 139 536 129Q546 142 536 144Z" />
      <g fill="#ffcf82">
        {[
          [541, 104],
          [532, 96],
          [544, 89],
          [526, 116],
          [552, 119],
        ].map(([x, y]) => (
          <circle key={x} cx={x} cy={y} r="1.15" />
        ))}
      </g>
      <path fill="url(#fade)" d="M0 0H810V180H0Z" />
    </svg>
  )
}
export default memo(Scene)
