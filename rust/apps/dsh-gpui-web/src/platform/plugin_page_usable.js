// Asked of the full Web client before the window shows it, and now and then
// after: what a person could use on the page right now. Answers `composer` for
// a message box or a dialog's button, `controls` for any other control,
// `unstyled` while a stylesheet is on its way, and `nothing`.
(() => {
  const sheets = [...document.querySelectorAll('link[rel~=stylesheet]:not([disabled])')]
  if (sheets.some((link) => link.sheet === null && link.dataset.dshGivenUp === undefined)) {
    for (const link of sheets) link.addEventListener('error', () => { link.dataset.dshGivenUp = '' }, { once: true })
    return 'unstyled'
  }
  // On top at its own middle, so one under a cover or off the screen is not counted.
  const reachable = (element) => {
    const { left, top, width, height } = element.getBoundingClientRect()
    if (width < 8 || height < 8) return false
    const hit = document.elementFromPoint(left + width / 2, top + height / 2)
    return hit !== null && (element.contains(hit) || hit.contains(element) && hit.closest('label, button, [role=button]') !== null)
  }
  const some = (selector) => [...document.querySelectorAll(selector)].some(reachable)
  if (some('[contenteditable=true], textarea, [role=textbox], [role=dialog] button, dialog button')) return 'composer'
  return some('button, a[href], input, select, [role=button], [role=menuitem], [role=tab]') ? 'controls' : 'nothing'
})()
