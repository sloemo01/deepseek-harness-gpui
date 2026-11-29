// Oracle UI extraction: dumps exact computed styles + geometry for every
// visible element of a surface into machine-readable JSON. Lanes clone from
// these specs instead of eyeballing screenshots.
// Usage: node extract-ui-spec.mjs <url> <out.json> [ready-wait-ms]
import { chromium } from '/Users/devin/repos/deepseek-harness/node_modules/.pnpm/playwright-core@1.61.1/node_modules/playwright-core/index.mjs';

const [url, out, waitMs = '4000'] = process.argv.slice(2);
const browser = await chromium.launch({
  executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  headless: true,
});
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
await page.goto(url, { waitUntil: 'networkidle', timeout: 60000 }).catch(() => {});
await page.waitForTimeout(Number(waitMs));

const spec = await page.evaluate(() => {
  const interesting = [
    'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft',
    'marginTop', 'marginRight', 'marginBottom', 'marginLeft',
    'borderTopLeftRadius', 'borderTopRightRadius', 'borderBottomLeftRadius', 'borderBottomRightRadius',
    'borderWidth', 'borderColor', 'borderStyle',
    'fontFamily', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing',
    'color', 'backgroundColor', 'boxShadow', 'opacity',
    'gap', 'rowGap', 'columnGap', 'display', 'alignItems', 'justifyContent',
    'width', 'height', 'maxWidth', 'minHeight', 'outline', 'textShadow', 'transform', 'zIndex', 'fill', 'stroke', 'strokeWidth', 'textAlign', 'textTransform', 'overflow', 'whiteSpace', 'wordBreak', 'backgroundImage', 'backgroundSize', 'objectFit', 'aspectRatio', 'flexDirection', 'flexWrap', 'position', 'inset', 'top', 'left', 'right', 'bottom',
  ];
  const rows = [];
  const iconRows = [];
  for (const svg of document.querySelectorAll('svg')) {
    const rect = svg.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) continue;
    const cs = getComputedStyle(svg);
    iconRows.push({
      x: +rect.x.toFixed(1), y: +rect.y.toFixed(1), w: +rect.width.toFixed(1), h: +rect.height.toFixed(1),
      fill: cs.fill, stroke: cs.stroke, color: cs.color,
      viewBox: svg.getAttribute('viewBox') || '',
      outerStart: (svg.outerHTML || '').slice(0, 120),
      childCount: svg.children.length,
      pathData: [...svg.querySelectorAll('path')].slice(0, 3).map(p => (p.getAttribute('d') || '').slice(0, 80)),
      parentText: (svg.parentElement && svg.parentElement.textContent || '').trim().slice(0, 40),
    });
  }
  const pseudoRows = [];
  for (const el of document.querySelectorAll('*')) {
    for (const pseudo of ['::before', '::after']) {
      const pcs = getComputedStyle(el, pseudo);
      if (pcs.content && pcs.content !== 'none' && pcs.content !== 'normal') {
        const rect = el.getBoundingClientRect();
        pseudoRows.push({
          pseudo, content: pcs.content.slice(0, 40),
          x: +rect.x.toFixed(1), y: +rect.y.toFixed(1),
          fontSize: pcs.fontSize, color: pcs.color, fontFamily: pcs.fontFamily.slice(0, 60),
          parentTag: el.tagName.toLowerCase(),
          parentText: (el.textContent || '').trim().slice(0, 40),
        });
      }
    }
  }
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT);
  let node;
  let id = 0;
  while ((node = walker.nextNode())) {
    const el = node;
    const rect = el.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) continue;
    if (rect.bottom < 0 || rect.right < 0 || rect.top > innerHeight || rect.left > innerWidth) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    const style = {};
    for (const prop of interesting) {
      const v = cs[prop];
      if (v && v !== 'none' && v !== 'normal' && v !== '0px' && v !== 'rgba(0, 0, 0, 0)' && v !== 'auto') {
        style[prop] = v;
      }
    }
    const path = [];
    let cur = el;
    while (cur && cur !== document.body) {
      const cls = typeof cur.className === 'string' && cur.className ? '.' + cur.className.trim().split(/\s+/).slice(0, 2).join('.') : '';
      path.unshift(cur.tagName.toLowerCase() + cls);
      cur = cur.parentElement;
    }
    rows.push({
      id: id++,
      path: path.join('>'),
      text: (el.childNodes.length && [...el.childNodes].some(n => n.nodeType === 3))
        ? (el.textContent || '').trim().slice(0, 60) : '',
      rect: { x: +rect.x.toFixed(1), y: +rect.y.toFixed(1), w: +rect.width.toFixed(1), h: +rect.height.toFixed(1) },
      style,
    });
  }
  return {
    url: location.href,
    viewport: { w: innerWidth, h: innerHeight },
    theme: document.documentElement.dataset.theme || document.documentElement.className || '',
    capturedAt: new Date().toISOString(),
    elements: rows,
    icons: iconRows,
    pseudoElements: pseudoRows,
  };
});

const fs = await import('fs');
fs.writeFileSync(out, JSON.stringify(spec, null, 1));
console.log('wrote', out, 'elements:', spec.elements.length);
await browser.close();
