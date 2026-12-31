// Page annotator for the DSH in-app browser. It runs in its own WebKit
// content world, so page scripts cannot see or call it; the app drives it
// with `__dshAnnotate.<command>()` and reads results the same way. Its UI
// lives in one closed shadow root so page styles do not reach it.
(() => {
  if (globalThis.__dshAnnotate) return;

  const ACCENT = '#4d6bfe';
  // Labels for the in-page note editor and its look; the app passes its own to start().
  const labels = { placeholder: 'What should change here?', save: 'Save', remove: 'Delete', dark: true };
  const state = {
    active: false,
    paused: false,
    // Off while the user browses the page between notes.
    picking: true,
    // The app's toolbar over the page, in viewport pixels; the pointer there
    // belongs to the app.
    block: null,
    marks: [],
    next: 1,
    drag: null,
    editing: null,
  };

  const host = document.createElement('dsh-annotate');
  host.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none;';
  const root = host.attachShadow({ mode: 'closed' });
  root.innerHTML = `
<style>
  :host { all: initial; }
  * { box-sizing: border-box; font-family: -apple-system, BlinkMacSystemFont, "Inter", sans-serif; }
  .hover { position: fixed; left: 0; top: 0; pointer-events: none; border: 1.5px solid ${ACCENT};
    background: ${ACCENT}14; border-radius: 6px; display: none; }
  .tag { position: fixed; left: 0; top: 0; pointer-events: none; display: none; height: 22px; padding: 0 8px;
    border-radius: 7px; background: ${ACCENT}; color: #fff; font-size: 11px; font-weight: 500; line-height: 22px;
    white-space: nowrap; overflow: hidden; box-shadow: 0 2px 8px rgba(0,0,0,.2); }
  .words { position: relative; display: inline-block; }
  .words span { display: inline-block; white-space: pre; }
  .area { position: fixed; pointer-events: none; border: 1.5px dashed ${ACCENT};
    background: ${ACCENT}10; border-radius: 6px; display: none; }
  .box { position: fixed; pointer-events: none; border: 1.5px solid ${ACCENT}; border-radius: 6px;
    background: ${ACCENT}0f; }
  .box.new { animation: pop 160ms ease-out; }
  .pin { position: fixed; pointer-events: auto; width: 22px; height: 22px; margin: -11px 0 0 -11px;
    border-radius: 11px; background: ${ACCENT}; color: #fff; font-size: 11px; font-weight: 600;
    display: flex; align-items: center; justify-content: center; cursor: pointer; transition: transform 160ms ease-out;
    box-shadow: 0 2px 8px rgba(0,0,0,.28), 0 0 0 2px #fff; }
  .pin.new { animation: pin 260ms cubic-bezier(.2,1.5,.4,1); }
  .pin:hover { transform: scale(1.12); }
  .note { --card: #fff; --ink: #1b1c20; --dim: #74777f; --line: rgba(0,0,0,.1); --field: #f4f5f7;
    --soft: rgba(0,0,0,.05); --danger: #cf3339;
    position: fixed; pointer-events: auto; width: 280px; padding: 12px; border-radius: 16px;
    background: var(--card); color: var(--ink); border: 1px solid var(--line);
    box-shadow: 0 12px 32px rgba(0,0,0,.2); transform-origin: 0 0; animation: note 280ms cubic-bezier(.2,1.3,.35,1); }
  .note.dark { --card: #26262a; --ink: #ececf1; --dim: #a1a1aa; --line: rgba(255,255,255,.12); --field: #1a1a1d;
    --soft: rgba(255,255,255,.08); --danger: #ff8a8a; box-shadow: 0 12px 32px rgba(0,0,0,.4); }
  .note .top { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; }
  .note .n { flex: none; min-width: 20px; height: 20px; padding: 0 6px; border-radius: 10px; background: ${ACCENT};
    color: #fff; font-size: 11px; font-weight: 600; line-height: 20px; text-align: center; }
  .note .what { min-width: 0; font-size: 12px; line-height: 20px; color: var(--dim); white-space: nowrap;
    overflow: hidden; text-overflow: ellipsis; }
  .note textarea { display: block; width: 100%; min-height: 68px; resize: vertical; border-radius: 10px;
    padding: 8px 10px; border: 1px solid transparent; background: var(--field); color: inherit; font-size: 13px;
    line-height: 18px; outline: none; transition: border-color 120ms ease-out, box-shadow 120ms ease-out; }
  .note textarea::placeholder { color: var(--dim); }
  .note textarea:focus { border-color: ${ACCENT}; box-shadow: 0 0 0 3px ${ACCENT}2e; }
  .note .row { display: flex; align-items: center; gap: 8px; margin-top: 10px; }
  .note .keys { margin-left: auto; font-size: 11px; color: var(--dim); }
  .note button { border: 0; border-radius: 9px; height: 28px; padding: 0 12px; font-size: 12px; font-weight: 500;
    cursor: pointer; background: transparent; color: inherit; transition: background 120ms ease-out; }
  .note button.save { background: ${ACCENT}; color: #fff; }
  .note button.save:hover { background: #3f5cf0; }
  .note button.del { margin-left: -4px; color: var(--danger); }
  .note button.del:hover { background: var(--soft); }
  @keyframes pop { from { opacity: 0; transform: scale(.96); } to { opacity: 1; transform: none; } }
  @keyframes pin { from { opacity: 0; transform: scale(.4); } to { opacity: 1; transform: none; } }
  @keyframes note { from { opacity: 0; transform: scale(.9); } to { opacity: 1; transform: none; } }
  @media (prefers-reduced-motion: reduce) { * { animation: none !important; transition: none !important; } }
</style>
<div class="hover"></div><div class="tag"><div class="words"></div></div><div class="area"></div><div class="layer"></div>`;
  const hover = root.querySelector('.hover');
  const tag = root.querySelector('.tag');
  const words = root.querySelector('.words');
  const area = root.querySelector('.area');
  const layer = root.querySelector('.layer');
  const pauseStyle = document.createElement('style');
  pauseStyle.textContent =
    '*,*::before,*::after{animation-play-state:paused!important;transition:none!important;}';

  const ours = (node) => node === host || (node && host.contains(node));

  // The deepest element under a point, through open shadow roots and
  // same-origin frames. Returns the element and the chain of frames above it.
  function deepAt(x, y) {
    let doc = document;
    let offsetX = 0;
    let offsetY = 0;
    const frames = [];
    let el = null;
    for (let guard = 0; guard < 32; guard++) {
      const found = doc.elementsFromPoint(x - offsetX, y - offsetY).find((n) => !ours(n));
      if (!found) break;
      el = found;
      while (el.shadowRoot) {
        const inner = el.shadowRoot.elementFromPoint(x - offsetX, y - offsetY);
        if (!inner || inner === el) break;
        el = inner;
      }
      if (el.tagName === 'IFRAME' || el.tagName === 'FRAME') {
        let inner;
        try { inner = el.contentDocument; } catch { inner = null; }
        if (inner) {
          const r = el.getBoundingClientRect();
          offsetX += r.left + el.clientLeft;
          offsetY += r.top + el.clientTop;
          frames.push(el);
          doc = inner;
          continue;
        }
      }
      break;
    }
    return el ? { el, frames, offsetX, offsetY } : null;
  }

  const cssEscape = (s) => (globalThis.CSS && CSS.escape ? CSS.escape(s) : s.replace(/[^\w-]/g, '\\$&'));

  // A CSS selector for `el` within its own root; `>>>` joins shadow hosts.
  function selectorIn(el) {
    const parts = [];
    let node = el;
    while (node && node.nodeType === 1) {
      const root = node.getRootNode();
      if (node.id && root.querySelectorAll('#' + cssEscape(node.id)).length === 1) {
        parts.unshift('#' + cssEscape(node.id));
        break;
      }
      let part = node.localName;
      const stable = [...node.classList].filter((c) => /^[a-zA-Z][\w-]{1,30}$/.test(c) && !/\d{3,}/.test(c)).slice(0, 2);
      if (stable.length) part += '.' + stable.map(cssEscape).join('.');
      const parent = node.parentElement;
      if (parent) {
        const same = [...parent.children].filter((c) => c.localName === node.localName);
        if (same.length > 1) part += `:nth-of-type(${same.indexOf(node) + 1})`;
      }
      parts.unshift(part);
      if (!parent) {
        if (root instanceof ShadowRoot) return selectorIn(root.host) + ' >>> ' + parts.join(' > ');
        break;
      }
      if (parent.localName === 'body' || parent.localName === 'html') {
        parts.unshift(parent.localName);
        break;
      }
      node = parent;
    }
    return parts.join(' > ');
  }

  function selector(hit) {
    const frames = hit.frames.map((f) => selectorIn(f));
    return [...frames, selectorIn(hit.el)].join(' |> ');
  }

  function describe(el) {
    const text = (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
    const name = el.getAttribute('aria-label') || el.getAttribute('alt') || el.getAttribute('title') || '';
    return { tag: el.localName, text: text.slice(0, 120), name: name.slice(0, 80) };
  }

  function pageRect(r, hit) {
    return {
      x: Math.round(r.left + (hit ? hit.offsetX : 0)),
      y: Math.round(r.top + (hit ? hit.offsetY : 0)),
      width: Math.round(r.width),
      height: Math.round(r.height),
    };
  }

  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  // A number that follows its target. `bounce` 0 stops there, more goes past it first.
  function spring(seconds, bounce) {
    const rate = (2 * Math.PI) / seconds;
    const drag = 2 * (1 - bounce) * rate;
    return {
      at: 0,
      to: 0,
      speed: 0,
      snap(value) { this.at = this.to = value; this.speed = 0; },
      step(time) {
        for (let left = time; left > 0; left -= 1 / 240) {
          const dt = Math.min(left, 1 / 240);
          this.speed += (rate * rate * (this.to - this.at) - drag * this.speed) * dt;
          this.at += this.speed * dt;
        }
        const moving = Math.abs(this.to - this.at) > 0.1 || Math.abs(this.speed) > 4;
        if (!moving) this.snap(this.to);
        return moving;
      },
    };
  }

  // The frame around the element under the pointer and the tag above it. Both
  // stay one thing that moves from element to element.
  const frame = { x: spring(0.34, 0.2), y: spring(0.34, 0.2), width: spring(0.34, 0.12), height: spring(0.34, 0.12) };
  const label = { x: spring(0.42, 0.36), y: spring(0.42, 0.36), width: spring(0.36, 0.2) };
  let framed = false;
  let labelled = false;
  let request = 0;
  let last = 0;
  // The element that the tag names, whose text is not read again on every move.
  let named = null;

  function place() {
    hover.style.transform = `translate(${frame.x.at}px, ${frame.y.at}px)`;
    hover.style.width = Math.max(0, frame.width.at) + 'px';
    hover.style.height = Math.max(0, frame.height.at) + 'px';
    tag.style.transform = `translate(${label.x.at}px, ${label.y.at}px)`;
    tag.style.width = Math.max(22, label.width.at) + 'px';
  }

  function run(now) {
    const time = Math.min(0.05, (now - last) / 1000);
    last = now;
    let moving = false;
    for (const value of [...Object.values(frame), ...Object.values(label)]) moving = value.step(time) || moving;
    place();
    request = moving ? requestAnimationFrame(run) : 0;
  }

  function send(values, targets, snap) {
    for (const [name, value] of Object.entries(targets)) {
      if (snap || calm.matches) values[name].snap(value);
      else values[name].to = value;
    }
  }

  // Move along with the page: what is on its way keeps going from there.
  function carry(value, to) {
    value.at += to - value.to;
    value.to = to;
  }

  function go() {
    place();
    if (request) return;
    last = performance.now();
    request = requestAnimationFrame(run);
  }

  // For each letter of `next` the letter of `old` that becomes it: the longest
  // common run of both in order, without single letters.
  function pairs(old, next) {
    const size = next.length + 1;
    const best = new Uint16Array((old.length + 1) * size);
    for (let i = old.length - 1; i >= 0; i--) {
      for (let j = next.length - 1; j >= 0; j--) {
        best[i * size + j] = old[i] === next[j]
          ? best[(i + 1) * size + j + 1] + 1
          : Math.max(best[(i + 1) * size + j], best[i * size + j + 1]);
      }
    }
    const from = new Map();
    for (let i = 0, j = 0; i < old.length && j < next.length;) {
      if (old[i] === next[j]) from.set(j++, i++);
      else if (best[(i + 1) * size + j] >= best[i * size + j + 1]) i++;
      else j++;
    }
    const joined = (j, by) => from.has(j + by) && from.get(j + by) === from.get(j) + by;
    return new Map([...from].filter(([j]) => joined(j, -1) || joined(j, 1)));
  }

  // Turn the words of the tag into `text`: letters in both slide to their new
  // place, the others fade.
  function say(text, snap) {
    if (words.dataset.text === text) return;
    words.dataset.text = text;
    const next = [...text];
    const old = snap || calm.matches ? [] : [...words.children].filter((letter) => !letter.dataset.gone);
    const left = words.getBoundingClientRect().left;
    const was = old.map((letter) => letter.getBoundingClientRect().left - left);
    const from = pairs(old.map((letter) => letter.textContent), next);
    const kept = new Set(from.values());
    const letters = next.map((character, at) => {
      const letter = from.has(at) ? old[from.get(at)] : document.createElement('span');
      for (const motion of letter.getAnimations()) motion.cancel();
      letter.textContent = character;
      return letter;
    });
    const gone = old.filter((_, at) => !kept.has(at));
    words.replaceChildren(...letters, ...gone);
    old.forEach((letter, at) => {
      if (kept.has(at)) return;
      letter.dataset.gone = '1';
      Object.assign(letter.style, { position: 'absolute', left: was[at] + 'px', top: 0 });
      const fade = letter.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 130, easing: 'ease-out', fill: 'forwards' });
      fade.onfinish = () => letter.remove();
    });
    if (!old.length) return;
    letters.forEach((letter, at) => {
      if (from.has(at)) {
        const way = was[from.get(at)] - letter.offsetLeft;
        if (Math.abs(way) < 0.5) return;
        letter.animate([{ transform: `translateX(${way}px)` }, { transform: 'none' }],
          { duration: 420, easing: 'cubic-bezier(.22,1,.36,1)' });
      } else {
        letter.animate([{ opacity: 0 }, { opacity: 1 }],
          { duration: 200, delay: 60, easing: 'ease-out', fill: 'backwards' });
      }
    });
  }

  // Put the tag with `text` above `r`, or inside its top edge at the top of the page.
  function showTag(r, text, snap) {
    const fresh = snap || !labelled;
    labelled = true;
    tag.style.display = 'block';
    say(text, fresh);
    const letters = [...words.children].filter((letter) => !letter.dataset.gone);
    const end = letters.at(-1);
    const width = Math.min(340, (end ? end.offsetLeft + end.offsetWidth : 0) + 16);
    send(label, { ...tagPlace(r, width), width }, fresh);
  }

  function tagPlace(r, width) {
    return {
      x: Math.max(4, Math.min(r.x, innerWidth - width - 4)),
      y: r.y >= 30 ? r.y - 26 : Math.max(4, r.y + 4),
    };
  }

  function hideHover() {
    framed = labelled = false;
    named = null;
    hover.style.display = 'none';
    tag.style.display = 'none';
  }

  // Keep the frame on its element while the page scrolls under the pointer.
  function followPage() {
    if (!named || !framed) return;
    if (!named.el.isConnected) {
      hideHover();
      return;
    }
    const r = pageRect(named.el.getBoundingClientRect(), named.hit);
    const at = tagPlace(r, label.width.to);
    carry(frame.x, r.x);
    carry(frame.y, r.y);
    carry(label.x, at.x);
    carry(label.y, at.y);
    place();
  }

  function showHover(hit) {
    if (!hit) {
      hideHover();
      return;
    }
    const r = pageRect(hit.el.getBoundingClientRect(), hit);
    if (named?.el !== hit.el) {
      const d = describe(hit.el);
      named = { el: hit.el, hit, text: d.tag + (d.name ? ` "${d.name}"` : d.text ? ` "${d.text.slice(0, 40)}"` : '') };
    }
    hover.style.display = 'block';
    send(frame, { x: r.x, y: r.y, width: r.width, height: r.height }, !framed);
    framed = true;
    showTag(r, named.text, false);
    go();
  }

  // Marks that were drawn before: only a new one comes in with a motion, not
  // all of them on every scroll.
  const drawn = new WeakSet();

  // Marks redraw into their own layer, so the open note editor is never
  // detached: a detached textarea loses focus and the typing goes to the page.
  const marksLayer = document.createElement('div');
  layer.append(marksLayer);

  function render() {
    marksLayer.textContent = '';
    for (const mark of state.marks) {
      const fresh = drawn.has(mark) ? '' : ' new';
      drawn.add(mark);
      for (const t of mark.targets) {
        if (!t.el || !t.el.isConnected) continue;
        const r = pageRect(t.el.getBoundingClientRect(), t.hit);
        const box = document.createElement('div');
        box.className = 'box' + fresh;
        Object.assign(box.style, { left: r.x + 'px', top: r.y + 'px', width: r.width + 'px', height: r.height + 'px' });
        marksLayer.append(box);
      }
      for (const r of mark.rects || []) {
        const box = document.createElement('div');
        box.className = 'box' + fresh;
        Object.assign(box.style, {
          left: r.x - scrollX + mark.scroll.x + 'px', top: r.y - scrollY + mark.scroll.y + 'px',
          width: r.width + 'px', height: r.height + 'px',
        });
        marksLayer.append(box);
      }
      const at = anchor(mark);
      const pin = document.createElement('div');
      pin.className = 'pin' + fresh;
      pin.textContent = String(mark.n);
      pin.style.left = at.x + 'px';
      pin.style.top = at.y + 'px';
      pin.addEventListener('mousedown', (e) => { e.stopPropagation(); e.preventDefault(); });
      pin.addEventListener('click', (e) => { e.stopPropagation(); edit(mark); });
      marksLayer.append(pin);
    }
    for (const panel of layer.querySelectorAll(':scope > .note')) {
      if (panel !== state.editing?.panel) panel.remove();
    }
    if (state.editing && state.editing.panel.parentNode !== layer) layer.append(state.editing.panel);
  }

  function anchor(mark) {
    const t = mark.targets.find((t) => t.el && t.el.isConnected);
    if (t) {
      const r = pageRect(t.el.getBoundingClientRect(), t.hit);
      return { x: r.x + r.width, y: r.y };
    }
    const r = (mark.rects || [])[0];
    if (r) return { x: r.x - scrollX + mark.scroll.x + r.width, y: r.y - scrollY + mark.scroll.y };
    return { x: 16, y: 16 };
  }

  function edit(mark) {
    const panel = document.createElement('div');
    panel.className = labels.dark ? 'note dark' : 'note';
    const top = document.createElement('div');
    top.className = 'top';
    top.append(
      Object.assign(document.createElement('span'), { className: 'n', textContent: String(mark.n) }),
      Object.assign(document.createElement('span'), { className: 'what', textContent: mark.summary }),
    );
    const input = document.createElement('textarea');
    input.placeholder = labels.placeholder;
    input.value = mark.note;
    const row = document.createElement('div');
    row.className = 'row';
    const del = Object.assign(document.createElement('button'), { className: 'del', textContent: labels.remove });
    const save = Object.assign(document.createElement('button'), { className: 'save', textContent: labels.save });
    const keys = Object.assign(document.createElement('span'), { className: 'keys', textContent: '⌘↵' });
    row.append(del, keys, save);
    panel.append(top, input, row);
    for (const ev of ['mousedown', 'mouseup', 'click', 'keydown', 'keyup', 'keypress', 'input']) {
      panel.addEventListener(ev, (e) => e.stopPropagation());
    }
    const close = (keep) => {
      if (keep) mark.note = input.value.trim();
      state.editing = null;
      render();
    };
    save.addEventListener('click', () => close(true));
    del.addEventListener('click', () => {
      state.marks = state.marks.filter((m) => m !== mark);
      renumber();
      state.editing = null;
      render();
    });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) close(true);
      if (e.key === 'Escape') close(true);
    });
    state.editing = { mark, panel, input };
    hideHover();
    render();
    // Beside the pin, inside the page and clear of the app's toolbar.
    const at = anchor(mark);
    const { offsetWidth: width, offsetHeight: height } = panel;
    const left = Math.max(8, Math.min(at.x + 14, innerWidth - width - 8));
    let below = Math.min(at.y + 14, innerHeight - height - 8);
    const b = state.block;
    if (b && left < b.x + b.w && left + width > b.x && below + height > b.y - 8) below = b.y - 8 - height;
    panel.style.left = left + 'px';
    panel.style.top = Math.max(8, below) + 'px';
    setTimeout(() => input.focus(), 0);
  }

  function renumber() {
    state.marks.forEach((m, i) => { m.n = i + 1; });
    state.next = state.marks.length + 1;
  }

  function add(mark) {
    mark.n = state.next++;
    mark.note = '';
    mark.scroll = { x: scrollX, y: scrollY };
    state.marks.push(mark);
    edit(mark);
  }

  function targetOf(hit) {
    const d = describe(hit.el);
    return { el: hit.el, hit, selector: selector(hit), ...d };
  }

  // Cmd/Ctrl-click collects elements into one pending mark; releasing the
  // modifier ends the group.
  let group = null;

  // Whether the annotator takes the pointer at a viewport point.
  function live(e) {
    if (!state.active || !state.picking) return false;
    const b = state.block;
    return !(b && e.clientX >= b.x && e.clientX <= b.x + b.w && e.clientY >= b.y && e.clientY <= b.y + b.h);
  }

  function onMove(e) {
    if (!live(e) || state.editing) { if (!state.drag) showHover(null); return; }
    if (state.drag) {
      const d = state.drag;
      const x = Math.min(d.x, e.clientX), y = Math.min(d.y, e.clientY);
      const w = Math.abs(e.clientX - d.x), h = Math.abs(e.clientY - d.y);
      if (w > 4 || h > 4) d.moved = true;
      Object.assign(area.style, { display: d.moved ? 'block' : 'none', left: x + 'px', top: y + 'px', width: w + 'px', height: h + 'px' });
      hover.style.display = 'none';
      framed = false;
      named = null;
      if (d.moved) {
        showTag({ x, y }, `${Math.round(w)} × ${Math.round(h)}`, true);
        go();
      }
      return;
    }
    showHover(deepAt(e.clientX, e.clientY));
  }

  function onDown(e) {
    if (!live(e) || ours(e.target) || e.button !== 0) return;
    // A press outside the open editor keeps what was typed and closes it.
    if (state.editing) {
      state.editing.mark.note = state.editing.input.value.trim();
      state.editing = null;
      render();
    }
    // A plain press on text starts a text selection, so leave it to the page.
    const sel = getSelection();
    if (sel && !sel.isCollapsed) sel.removeAllRanges();
    if (e.altKey) {
      state.drag = { x: e.clientX, y: e.clientY, moved: false };
      e.preventDefault();
      e.stopPropagation();
    }
  }

  function onUp(e) {
    if (!state.active || ours(e.target)) return;
    if (state.drag) {
      const d = state.drag;
      state.drag = null;
      area.style.display = 'none';
      showHover(null);
      if (d.moved) {
        const rect = {
          x: Math.min(d.x, e.clientX) + scrollX, y: Math.min(d.y, e.clientY) + scrollY,
          width: Math.abs(e.clientX - d.x), height: Math.abs(e.clientY - d.y),
        };
        const inside = [...document.querySelectorAll('body *')].filter((el) => {
          if (ours(el)) return false;
          const r = el.getBoundingClientRect();
          return r.width > 0 && r.left + scrollX >= rect.x && r.top + scrollY >= rect.y &&
            r.right + scrollX <= rect.x + rect.width && r.bottom + scrollY <= rect.y + rect.height;
        }).filter((el, _, all) => !all.some((o) => o !== el && o.contains(el))).slice(0, 12);
        add({
          kind: 'area',
          rects: [rect],
          targets: inside.map((el) => targetOf({ el, frames: [], offsetX: 0, offsetY: 0 })),
          summary: `area ${Math.round(rect.width)}×${Math.round(rect.height)}`,
        });
      }
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    const sel = getSelection();
    if (sel && !sel.isCollapsed && sel.toString().trim()) {
      const range = sel.getRangeAt(0);
      const text = sel.toString().replace(/\s+/g, ' ').trim();
      const container = range.commonAncestorContainer.nodeType === 1
        ? range.commonAncestorContainer : range.commonAncestorContainer.parentElement;
      const rects = [...range.getClientRects()].slice(0, 8).map((r) => ({
        x: r.left + scrollX, y: r.top + scrollY, width: r.width, height: r.height,
      }));
      sel.removeAllRanges();
      add({
        kind: 'text',
        quote: text.slice(0, 400),
        rects,
        targets: container ? [targetOf({ el: container, frames: [], offsetX: 0, offsetY: 0 })].map((t) => ({ ...t, el: null })) : [],
        summary: `"${text.slice(0, 60)}"`,
      });
    }
  }

  function onClick(e) {
    if (!live(e) || ours(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    if (getSelection() && !getSelection().isCollapsed) return;
    const hit = deepAt(e.clientX, e.clientY);
    if (!hit) return;
    if (e.metaKey || e.ctrlKey) {
      if (!group) {
        group = { kind: 'elements', targets: [], summary: '' };
      }
      if (!group.targets.some((t) => t.el === hit.el)) group.targets.push(targetOf(hit));
      group.summary = `${group.targets.length} elements`;
      if (!group.added) {
        group.added = true;
        group.n = state.next++;
        group.note = '';
        group.scroll = { x: scrollX, y: scrollY };
        state.marks.push(group);
      }
      render();
      return;
    }
    const t = targetOf(hit);
    add({ kind: 'element', targets: [t], summary: t.tag + (t.name ? ` "${t.name}"` : t.text ? ` "${t.text.slice(0, 40)}"` : '') });
  }

  function onKeyUp(e) {
    if ((e.key === 'Meta' || e.key === 'Control') && group) {
      const mark = group;
      group = null;
      edit(mark);
    }
  }

  function onKeyDown(e) {
    if (state.active && e.key === 'Escape' && !state.editing) api.stop();
  }

  const swallow = (e) => { if (live(e) && !ours(e.target)) { e.stopPropagation(); } };
  const reposition = () => { if (state.active) { render(); followPage(); } };

  function setPaused(on) {
    state.paused = on;
    if (on) {
      document.documentElement.append(pauseStyle);
      for (const media of document.querySelectorAll('video, audio')) {
        if (!media.paused) { media.dataset.dshPaused = '1'; media.pause(); }
      }
      for (const anim of document.getAnimations ? document.getAnimations() : []) {
        try { anim.pause(); } catch {}
      }
    } else {
      pauseStyle.remove();
      for (const media of document.querySelectorAll('[data-dsh-paused]')) {
        delete media.dataset.dshPaused;
        media.play().catch(() => {});
      }
      for (const anim of document.getAnimations ? document.getAnimations() : []) {
        try { if (anim.playState === 'paused') anim.play(); } catch {}
      }
    }
  }

  function markdown() {
    const lines = [];
    lines.push(`## Page annotations: ${document.title || location.host}`);
    lines.push('');
    lines.push(`- URL: ${location.href}`);
    lines.push(`- Viewport: ${innerWidth}×${innerHeight}, scrolled to ${Math.round(scrollX)}, ${Math.round(scrollY)}`);
    lines.push('');
    for (const mark of state.marks) {
      lines.push(`### ${mark.n}. ${mark.note || '(no note)'}`);
      if (mark.quote) lines.push(`- Selected text: "${mark.quote}"`);
      for (const r of mark.rects || []) {
        if (mark.kind === 'area') lines.push(`- Area: x ${Math.round(r.x)}, y ${Math.round(r.y)}, ${Math.round(r.width)}×${Math.round(r.height)} (page coordinates)`);
      }
      for (const t of mark.targets) {
        let where = '';
        if (t.el && t.el.isConnected) {
          const r = pageRect(t.el.getBoundingClientRect(), t.hit);
          where = ` at x ${r.x + Math.round(scrollX)}, y ${r.y + Math.round(scrollY)}, ${r.width}×${r.height}`;
        }
        const label = t.name ? ` "${t.name}"` : t.text ? ` "${t.text.slice(0, 80)}"` : '';
        lines.push(`- \`${t.selector}\` (${t.tag}${label})${where}`);
      }
      lines.push('');
    }
    return lines.join('\n').trimEnd();
  }

  const api = {
    start(given) {
      Object.assign(labels, given || {});
      if (state.active) return api.status();
      state.active = true;
      state.picking = true;
      document.documentElement.append(host);
      addEventListener('mousemove', onMove, true);
      addEventListener('mousedown', onDown, true);
      addEventListener('mouseup', onUp, true);
      addEventListener('click', onClick, true);
      addEventListener('keydown', onKeyDown, true);
      addEventListener('keyup', onKeyUp, true);
      for (const ev of ['pointerdown', 'pointerup', 'dblclick', 'auxclick', 'submit']) addEventListener(ev, swallow, true);
      addEventListener('scroll', reposition, true);
      addEventListener('resize', reposition);
      document.documentElement.style.setProperty('cursor', 'crosshair', 'important');
      render();
      return api.status();
    },
    stop() {
      state.active = false;
      state.editing = null;
      showHover(null);
      removeEventListener('mousemove', onMove, true);
      removeEventListener('mousedown', onDown, true);
      removeEventListener('mouseup', onUp, true);
      removeEventListener('click', onClick, true);
      removeEventListener('keydown', onKeyDown, true);
      removeEventListener('keyup', onKeyUp, true);
      for (const ev of ['pointerdown', 'pointerup', 'dblclick', 'auxclick', 'submit']) removeEventListener(ev, swallow, true);
      removeEventListener('scroll', reposition, true);
      removeEventListener('resize', reposition);
      document.documentElement.style.removeProperty('cursor');
      if (state.paused) setPaused(false);
      host.remove();
      return api.status();
    },
    pause(on) { setPaused(Boolean(on)); return api.status(); },
    pick(on) {
      state.picking = Boolean(on);
      if (!state.picking) showHover(null);
      if (state.active) {
        if (state.picking) document.documentElement.style.setProperty('cursor', 'crosshair', 'important');
        else document.documentElement.style.removeProperty('cursor');
      }
      return api.status();
    },
    block(rect) { state.block = rect || null; return null; },
    clear() { state.marks = []; state.editing = null; renumber(); render(); return api.status(); },
    status() { return JSON.stringify({ active: state.active, paused: state.paused, picking: state.picking, count: state.marks.length }); },
    collect() {
      if (state.editing) state.editing.mark.note = state.editing.input.value.trim();
      return state.marks.length ? markdown() : '';
    },
  };
  globalThis.__dshAnnotate = api;
})();
