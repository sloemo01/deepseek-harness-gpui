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
  }
})
