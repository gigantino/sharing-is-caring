const { documentElement: root, head, body } = document
const flood = Object.assign(document.createElement('div'), { className: 'flood', innerHTML: '<div></div>' })
const sheet = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: '/blood.css' })
const logo = Object.assign(new Image(), { src: '/blood.svg' })
const styled = new Promise(resolve => { sheet.onload = sheet.onerror = resolve })
const settled = () => Promise.all(flood.getAnimations({ subtree: true }).map(({ finished }) => finished)).catch(() => {})
const [icon, color] = ['link[rel=icon]', 'meta[name=theme-color]'].map(name => document.querySelector(name))
const plain = [icon.href, color.content, document.title]
const red = ['/blood.svg', '#5e1022', 'Sharing is Caring 🩸 Written in Blood']

head.append(sheet)

export async function bleed(on, quietly = false) {
  await Promise.all([styled, logo.decode().catch(() => {})])
  flood.className = 'flood'
  if (!quietly) body.append(flood)
  await settled()
  root.classList.toggle('blood', on)
  document.querySelector('#heal').hidden = !on
  if (!on) document.querySelector('#vein').focus();
  [icon.href, color.content, document.title] = on ? red : plain
  history.replaceState(null, '', on ? '#blood' : location.pathname + location.search)
  flood.classList.add('drains')
  await settled()
  flood.remove()
}
