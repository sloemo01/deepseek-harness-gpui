// Whether the plugin page shows anything outside the seats GPUI places itself.
// Anything too large to check counts as showing.
(() => {
  const INTERNAL = new Set(['dsh-plugin-host', 'dsh-plugin-surface', 'dsh-plugin-titles', 'dsh-composer-anchors'])
  const MEDIA = new Set(['canvas', 'img', 'video', 'iframe', 'object', 'embed', 'svg'])
  const clear = (color) => color === 'transparent' || /^rgba\(.*, 0\)$/.test(color)
  const box = (style) => !clear(style.backgroundColor) || style.backgroundImage !== 'none' || style.boxShadow !== 'none'
    || (style.outlineStyle !== 'none' && parseFloat(style.outlineWidth) > 0)
    || ['Top', 'Right', 'Bottom', 'Left'].some(side => style[`border${side}Style`] !== 'none'
      && parseFloat(style[`border${side}Width`]) > 0 && !clear(style[`border${side}Color`]))
  let budget = 4000
  const paints = (element) => {
    if (--budget < 0) return true
    const style = getComputedStyle(element)
    if (style.display === 'none' || style.opacity === '0') return false
    const rect = element.getBoundingClientRect()
    // Text for screen readers is commonly kept in a 1px box.
    if (style.visibility === 'visible' && rect.width >= 2 && rect.height >= 2
      && rect.right > 0 && rect.bottom > 0 && rect.left < innerWidth && rect.top < innerHeight) {
      if (MEDIA.has(element.localName) || box(style)) return true
      for (const node of element.childNodes) if (node.nodeType === 3 && node.data.trim() !== '') return true
      for (const part of ['::before', '::after']) {
        const pseudo = getComputedStyle(element, part)
        if (pseudo.content !== 'none' && pseudo.content !== 'normal' && (pseudo.content !== '""' || box(pseudo))) return true
      }
    }
    if (element.shadowRoot) for (const child of element.shadowRoot.children) if (paints(child)) return true
    for (const child of element.children) if (paints(child)) return true
    return false
  }
  for (const child of document.body.children) {
    if (child.id === 'root') {
      for (const added of child.querySelectorAll('[data-gpui-additive]')) if (paints(added)) return 'true'
    } else if (!INTERNAL.has(child.id) && !child.classList.contains('dsh-plugin-shared-surface') && paints(child)) return 'true'
  }
  return 'false'
})()
