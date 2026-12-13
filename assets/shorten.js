// Fetch the parser on first use. The pasted URL stays in the browser.
let parser
export async function shorten(input) {
  parser ??= import('./pkg/links.js').then(async module => {
    await module.default()
    return module.shorten
  })
  return (await parser)(input)
}
