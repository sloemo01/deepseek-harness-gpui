((names) => {
  const { body, documentElement: root } = document;
  if (!body || !document.getElementById('root')) return null;
  const candidates = new Set();
  const collect = style => {
    for (const name of Array.from(style)) {
      if (names.includes(name)) candidates.add(name);
    }
  };
  const visit = rules => {
    for (const rule of rules) {
      if (rule instanceof CSSMediaRule && !matchMedia(rule.conditionText).matches) continue;
      if (rule instanceof CSSSupportsRule && !CSS.supports(rule.conditionText)) continue;
      if (rule.style && rule.selectorText) {
        try {
          if (body.matches(rule.selectorText) || root.matches(rule.selectorText)) collect(rule.style);
        } catch (error) {
          if (!(error instanceof DOMException)) throw error;
        }
      }
      if (rule.cssRules) visit(rule.cssRules);
    }
  };
  collect(root.style);
  collect(body.style);
  for (const sheet of document.styleSheets) {
    const owner = sheet.ownerNode;
    if (owner?.tagName !== 'STYLE' || owner.dataset.plugin?.startsWith('@deepseek-ai/dsh-')) continue;
    if (!sheet.disabled) visit(sheet.cssRules);
  }
  // The bridge pins root paint transparent (GPUI is the page). Read what the
  // plugin intends: put back its own inline root paint for this synchronous
  // read, so no frame ever paints it, and restore the hold in `finally`.
  const held = [];
  for (const element of [root, body]) {
    const own = JSON.parse(element.dataset.gpuiRootPaint ?? '{}');
    for (const property of ['background-color', 'background-image']) {
      held.push([element, property, element.style.getPropertyValue(property), element.style.getPropertyPriority(property)]);
      if (own[property]) element.style.setProperty(property, own[property][0], own[property][1]);
      else element.style.removeProperty(property);
    }
  }
  const computed = getComputedStyle(body);
  const rootStyle = getComputedStyle(root);
  const probe = document.createElement('span');
  probe.hidden = true;
  body.append(probe);
  const pixel = document.createElement('canvas');
  pixel.width = 1;
  pixel.height = 1;
  const pixelContext = pixel.getContext('2d', { willReadFrequently: true });
  const normalizeColor = value => {
    if (!pixelContext) return value;
    // Canvas resolves the whole CSS Color 4 grammar into device pixels. The
    // native parser consumes only legacy rgb/rgba triples, so this conversion
    // is what preserves oklch(), color-mix(), color() and space-separated rgb().
    pixelContext.fillStyle = '#000001';
    pixelContext.fillStyle = value;
    if (pixelContext.fillStyle === '#000001') return null;
    pixelContext.clearRect(0, 0, 1, 1);
    pixelContext.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = pixelContext.getImageData(0, 0, 1, 1).data;
    return `rgba(${r}, ${g}, ${b}, ${Math.round((a / 255) * 1000) / 1000})`;
  };
  try {
    const colors = {};
    for (const name of candidates) {
      const value = computed.getPropertyValue(name).trim();
      if (!CSS.supports('color', value)) continue;
      probe.style.setProperty('color', value, 'important');
      const resolved = normalizeColor(getComputedStyle(probe).color);
      if (resolved !== null) colors[name] = resolved;
    }
    const image = [computed.backgroundImage, rootStyle.backgroundImage]
      .map(value => /^url\("(.*)"\)$/.exec(value)?.[1])
      .find(Boolean);
    let wallpaper = null;
    if (image) {
      const url = new URL(image, document.baseURI);
      if (url.origin === location.origin) wallpaper = url.pathname + url.search;
    }
    return JSON.stringify({ colors, wallpaper });
  } finally {
    probe.remove();
    for (const [element, property, value, priority] of held) {
      if (value) element.style.setProperty(property, value, priority);
      else element.style.removeProperty(property);
    }
  }
})
