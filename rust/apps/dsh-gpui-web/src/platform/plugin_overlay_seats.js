// The seats of floating plugin content are as large as the window, and the
// page reports every fixed element that takes the pointer as an area of its
// own: the window under them got no click and no wheel. Only what a plugin
// puts in a seat takes the pointer.
//
// The Web client scrolls a plugin's view of the chat in the area above the
// message box, and cuts a plugin's page and its tab off at their edges.
() => {
  const style = document.createElement('style')
  style.textContent = `
    .dsh-plugin-shared-surface[data-plugin-hit=dom] { pointer-events: none }
    .dsh-plugin-shared-surface[data-plugin-hit=dom] > * { pointer-events: auto }
    .dsh-plugin-shared-surface[data-plugin-shared-surface^="view-"] { overflow-y: auto }
    .dsh-plugin-shared-surface:is([data-plugin-shared-surface^="main-"], [data-plugin-shared-surface^="pane-"]) { overflow: hidden }
  `
  const add = () => (document.head ?? document.documentElement).append(style)
  if (document.documentElement) add()
  else document.addEventListener('readystatechange', add, { once: true })
}
