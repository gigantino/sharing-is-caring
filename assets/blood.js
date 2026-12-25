const css = `
:root.blood { --ink: #2b0711; --violet: #c4142f; --muted: #7d3a47; background: #5e1022 }
.blood body { color: var(--ink); background: radial-gradient(circle, #7a1b30 1px, transparent 1.2px) center / 20px 20px #5e1022 }
.blood main > img { width: clamp(150px, 38vw, 205px) }
.blood h1 { color: #fff0e6 }
.blood main > p, .blood .examples, .blood .tools button, .blood main > footer > * { color: #f3c6c6 }
.blood main > form { background: #fff0e6 }
.blood input::placeholder { color: #a06a75 }
.blood main > form:focus-within { outline-color: #ff7a88 }
.blood button[type=submit]:hover, .blood .copy:hover { background: #a00f26 }
.blood .examples button:hover, .blood .tools button:hover, .blood #translate.active { color: white; background: #ffffff1f }
.blood main > footer > :is(:hover, :focus-visible) { color: white }
.blood output { color: #ffd9d9 }
.blood output.error { color: #ffb3b3 }
.blood dialog { background: #fff8f4 }
.blood dialog::backdrop { background: #2b0711aa }
.blood .share, .blood #setup a, .blood #prefix, .blood #format { background: #ffe1dc; color: #a00f26 }
.flood { position: fixed; z-index: 9; inset: 0; pointer-events: none; overflow: hidden }
.flood div { position: absolute; inset: -30px 0 auto; height: calc(100% + 220px); will-change: transform; background: linear-gradient(#dc1f3a, #dc1f3a) 0 29px / 100% calc(100% - 218px) no-repeat, url("data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="280" height="30"><path fill="#dc1f3a" d="M0 16C35-6 105-4 140 16S245 38 280 16V30H0Z"/></svg>')}") top left / 280px 30px repeat-x, url("data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="420" height="190"><path fill="#dc1f3a" d="M0 0H420V24a23 20 0 0 0 -23 20V108a13 13 0 0 1 -26 0V44a23 20 0 0 0 -23-20a23 20 0 0 0 -23 20V60a10 10 0 0 1 -20 0V44a23 20 0 0 0 -23-20a23 20 0 0 0 -23 20V170a15 15 0 0 1 -30 0V44a23 20 0 0 0 -23-20a23 20 0 0 0 -23 20V82a11 11 0 0 1 -22 0V44a23 20 0 0 0 -23-20a23 20 0 0 0 -23 20V132a14 14 0 0 1 -28 0V44a23 20 0 0 0 -23-20a23 20 0 0 0 -23 20V64a9 9 0 0 1 -18 0V44a23 20 0 0 0 -23-20V0Z"/></svg>')}") bottom left / 420px 190px repeat-x }
`
const root = document.documentElement
const logo = document.querySelector('main > img')
const icon = document.querySelector('link[rel=icon]')
const color = document.querySelector('meta[name=theme-color]')
const calm = matchMedia('(prefers-reduced-motion: reduce)')
const plain = { logo: logo.getAttribute('src'), icon: icon.getAttribute('href'), color: color.content, title: document.title }
let busy = false

document.head.append(Object.assign(document.createElement('style'), { textContent: css }))

function wear(on) {
  root.classList.toggle('blood', on)
  logo.src = on ? '/blood.svg' : plain.logo
  logo.height = on ? 195 : 116
  icon.href = on ? '/blood.svg' : plain.icon
  color.content = on ? '#5e1022' : plain.color
  document.title = on ? 'Sharing is Caring 🩸 Written in Blood' : plain.title
  history.replaceState(null, '', on ? '#blood' : location.pathname + location.search)
}

async function pour(on) {
  const flood = Object.assign(document.createElement('div'), { className: 'flood', innerHTML: '<div></div>' })
  document.body.append(flood)
  const sheet = flood.firstChild
  const move = (from, to, easing, duration) => sheet.animate(
    [{ transform: `translateY(${from})` }, { transform: `translateY(${to})` }], { duration, easing, fill: 'both' }).finished
  try {
    await move('-100%', '0', 'cubic-bezier(.45, 0, .7, .6)', 900)
    wear(on)
    await logo.decode().catch(() => {})
    await move('0', '100%', 'cubic-bezier(.3, .4, .4, 1)', 900)
  } finally {
    flood.remove()
  }
}

export async function bleed(on = !root.classList.contains('blood'), quietly = calm.matches) {
  if (busy || on === root.classList.contains('blood')) return
  busy = true
  try {
    await (quietly ? wear(on) : pour(on))
  } finally {
    busy = false
  }
}
