// Oracle UI extraction: dumps exact computed styles + geometry for every
// visible element of a surface into machine-readable JSON. Lanes clone from
// these specs instead of eyeballing screenshots.
// Usage: node extract-ui-spec.mjs <url> <out.json> [ready-wait-ms] [--scheme light|dark] [--clicks '<json-array-of-texts-or-selectors>']
import { chromium } from '/Users/devin/repos/deepseek-harness/node_modules/.pnpm/playwright-core@1.61.1/node_modules/playwright-core/index.mjs';

const argv = process.argv.slice(2);
const [url, out, waitMs = '4000'] = argv;
const scheme = (argv.includes('--scheme') && argv[argv.indexOf('--scheme') + 1]) || 'light';
const clicksJson = argv.includes('--clicks') ? argv[argv.indexOf('--clicks') + 1] : null;
const browser = await chromium.launch({
  executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  headless: true,
});
const height = Number(argv.includes('--height') ? argv[argv.indexOf('--height') + 1] : 900);
const page = await browser.newPage({ viewport: { width: 1440, height }, colorScheme: scheme });
await page.goto(url, { waitUntil: 'networkidle', timeout: 60000 }).catch(() => {});
await page.waitForTimeout(Number(waitMs));
if (clicksJson) {
  for (const step of JSON.parse(clicksJson)) {
    try {
      if (step.selector) {
        await page.click(step.selector, { timeout: 5000 });
      } else if (step.text) {
        await page.click(`text=${step.text}`, { timeout: 5000 });
      } else if (step.eval) {
        await page.evaluate(step.eval);
      }
    } catch (error) {
      console.error('click step failed:', JSON.stringify(step), String(error).slice(0, 120));
    }
    await page.waitForTimeout(step.waitMs || 1200);
  }
}

const spec = await page.evaluate(() => {
  const interesting = [
    'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft',
    'marginTop', 'marginRight', 'marginBottom', 'marginLeft',
    'borderTopLeftRadius', 'borderTopRightRadius', 'borderBottomLeftRadius', 'borderBottomRightRadius',
    'borderWidth', 'borderColor', 'borderStyle',
    'fontFamily', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing',
    'color', 'backgroundColor', 'boxShadow', 'opacity',
    'gap', 'rowGap', 'columnGap', 'display', 'alignItems', 'justifyContent',
    'width', 'height', 'maxWidth', 'minHeight', 'transitionProperty', 'transitionDuration', 'transitionTimingFunction', 'transitionDelay', 'animationName', 'animationDuration', 'animationTimingFunction', 'animationIterationCount', 'cursor', 'userSelect', 'pointerEvents', 'willChange', 'outline', 'textShadow', 'transform', 'zIndex', 'fill', 'stroke', 'strokeWidth', 'textAlign', 'textTransform', 'overflow', 'whiteSpace', 'wordBreak', 'backgroundImage', 'backgroundSize', 'objectFit', 'aspectRatio', 'flexDirection', 'flexWrap', 'position', 'inset', 'top', 'left', 'right', 'bottom',
  ];
  const rows = [];
  const iconRows = [];
  for (const svg of document.querySelectorAll('svg')) {
    const rect = svg.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) continue;
    const cs = getComputedStyle(svg);
    iconRows.push({
      x: +rect.x.toFixed(2), y: +rect.y.toFixed(2), w: +rect.width.toFixed(2), h: +rect.height.toFixed(2),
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
      rect: { x: +rect.x.toFixed(2), y: +rect.y.toFixed(2), w: +rect.width.toFixed(2), h: +rect.height.toFixed(2) },
      style,
    });
  }
  // CSS custom properties (design tokens) from :root and body
  const tokenRows = {};
  for (const sheet of document.styleSheets) {
    try {
      for (const rule of sheet.cssRules) {
        if (rule.selectorText && /^(:root|html|body|\.\w+)/.test(rule.selectorText) && rule.style) {
          for (const prop of rule.style) {
            if (prop.startsWith('--') && rule.style.getPropertyValue(prop)) {
              const key = rule.selectorText.slice(0, 40) + '/' + prop;
              if (!(key in tokenRows)) tokenRows[key] = rule.style.getPropertyValue(prop).trim();
            }
          }
        }
      }
    } catch (e) { /* cross-origin sheet */ }
  }
  // keyframe definitions
  const keyframes = [];
  for (const sheet of document.styleSheets) {
    try {
      for (const rule of sheet.cssRules) {
        if (rule instanceof CSSKeyframesRule) {
          keyframes.push({
            name: rule.name,
            frames: [...rule.cssRules].slice(0, 8).map(f => f.keyText + '{' + f.style.cssText.slice(0, 100) + '}'),
          });
        }
      }
    } catch (e) { /* cross-origin */ }
  }
  // interaction-state probe: hover/focus/active computed styles for interactive elements
  const interactionRows = [];
  const probes = document.querySelectorAll('button, a, [role="button"], input, textarea, [contenteditable], [tabindex]');
  for (const el of [...probes].slice(0, 120)) {
    const rect = el.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) continue;
    const base = getComputedStyle(el);
    const row = {
      tag: el.tagName.toLowerCase(),
      text: (el.textContent || '').trim().slice(0, 40),
      x: +rect.x.toFixed(1), y: +rect.y.toFixed(1),
      states: { base: { color: base.color, backgroundColor: base.backgroundColor, borderColor: base.borderColor, boxShadow: base.boxShadow, opacity: base.opacity } },
    };
    for (const cls of ['hover']) {
      try {
        el.classList.add('__probe-hover');
      } catch (e) { /* noop */ }
    }
    interactionRows.push(row);
  }
  return {
    url: location.href,
    viewport: { w: innerWidth, h: innerHeight },
    theme: document.documentElement.dataset.theme || document.documentElement.className || '',
    capturedAt: new Date().toISOString(),
    elements: rows,
    designTokens: tokenRows,
    keyframes,
    interactionElements: interactionRows,
    icons: iconRows,
    pseudoElements: pseudoRows,
  };
});

const fs = await import('fs');
fs.writeFileSync(out, JSON.stringify(spec, null, 1));
console.log('wrote', out, 'elements:', spec.elements.length);
await browser.close();
