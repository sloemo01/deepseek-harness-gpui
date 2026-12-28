// The seats of floating plugin content are as large as the window, and the
// page reports every fixed element that takes the pointer as an area of its
// own: the window under them got no click and no wheel. Only what a plugin
// puts in a seat takes the pointer.
//
// The Web client scrolls a plugin's view of the chat in the area above the
// message box, and cuts a plugin's page and its tab off at their edges. All
// three are columns there: a plugin fills them with `flex: 1`. A page and a tab
// are as high as their place; a view is at least that high and grows with what
// is in it.
() => {
  const style = document.createElement('style')
  style.textContent = `
    .dsh-plugin-shared-surface[data-plugin-hit=dom] { pointer-events: none }
    .dsh-plugin-shared-surface[data-plugin-hit=dom] > * { pointer-events: auto }
    .dsh-plugin-shared-surface[data-plugin-shared-surface^="view-"] { display: flex; flex-direction: column; overflow-y: auto }
    .dsh-plugin-shared-surface[data-plugin-shared-surface^="view-"] > .dsh-plugin-surface-root { flex: 1 0 auto; height: auto !important }
    .dsh-plugin-shared-surface:is([data-plugin-shared-surface^="main-"], [data-plugin-shared-surface^="pane-"]) { overflow: hidden }
    .dsh-plugin-shared-surface:is([data-plugin-shared-surface^="main-"], [data-plugin-shared-surface^="pane-"], [data-plugin-shared-surface^="view-"]) > .dsh-plugin-surface-root { display: flex; flex-direction: column }
  `
  const add = () => (document.head ?? document.documentElement).append(style)
  if (document.documentElement) add()
  else document.addEventListener('readystatechange', add, { once: true })
}
