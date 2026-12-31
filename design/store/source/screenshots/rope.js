// A two-ply twisted cord, drawn strand by strand along any SVG path, with khipu long knots.
// rope(svgGroup, d, {w, pitch, tilt, c1, c2, hi, knots:[{at, turns}], shadow})
const NS = 'http://www.w3.org/2000/svg';
let ropeId = 0;
function el(tag, attrs, parent) {
  const e = document.createElementNS(NS, tag);
  for (const k in attrs) e.setAttribute(k, attrs[k]);
  if (parent) parent.appendChild(e);
  return e;
}
function rope(root, d, o) {
  o = Object.assign({ w: 30, pitch: 0, tilt: 34, c1: '#211B37', c2: '#3A3058', hi: '#7A6BA8', knots: [], shadow: '#211b3726', seed: 1 }, o);
  const pitch = o.pitch || o.w * 0.62;
  const id = 'r' + (++ropeId);
  const probe = el('path', { d, fill: 'none' }, root);
  const L = probe.getTotalLength();
  const at = s => probe.getPointAtLength(Math.max(0, Math.min(L, s)));
  const ang = s => { const a = at(s - 1), b = at(s + 1); return Math.atan2(b.y - a.y, b.x - a.x) * 180 / Math.PI; };
  let rnd = o.seed * 9301 + 49297; const rand = () => (rnd = (rnd * 9301 + 49297) % 233280) / 233280;
  // flat offset shadow, same as the paper tags
  el('path', { d, fill: 'none', stroke: o.shadow, 'stroke-width': o.w, 'stroke-linecap': 'round', transform: 'translate(14 20)' }, root);
  // the cord's silhouette doubles as the mask the strands are clipped to
  const defs = el('defs', {}, root);
  const mask = el('mask', { id, maskUnits: 'userSpaceOnUse', x: -200, y: -200, width: 4400, height: 2600 }, defs);
  el('path', { d, fill: 'none', stroke: '#fff', 'stroke-width': o.w, 'stroke-linecap': 'round' }, mask);
  el('path', { d, fill: 'none', stroke: o.c1, 'stroke-width': o.w, 'stroke-linecap': 'round' }, root);
  const g = el('g', { mask: `url(#${id})` }, root);
  const r = o.w / 2;
  let i = 0;
  for (let s = -pitch; s < L + pitch; s += pitch, i++) {
    const p = at(s), a = ang(s);
    const t = el('g', { transform: `translate(${p.x.toFixed(1)} ${p.y.toFixed(1)}) rotate(${(a + 90 - o.tilt + (rand() - .5) * 6).toFixed(1)})` }, g);
    // one turn of a strand: a slanted bead across the cord, lit on one shoulder
    el('ellipse', { cx: 0, cy: 0, rx: r * 1.25, ry: pitch * 0.5, fill: i % 2 ? o.c2 : o.c1 }, t);
    el('ellipse', { cx: -r * 0.35, cy: -pitch * 0.14, rx: r * 0.55, ry: pitch * 0.16, fill: o.hi, opacity: .55 }, t);
    el('line', { x1: -r * 1.3, y1: pitch * 0.5, x2: r * 1.3, y2: pitch * 0.5, stroke: o.c1, 'stroke-width': Math.max(2, pitch * 0.12), opacity: .9 }, t);
  }
  // long knots: a coil of tight turns that swells past the cord
  for (const k of o.knots) {
    const s0 = k.at * L, n = k.turns || 4, kp = o.w * 0.42;
    for (let j = 0; j < n; j++) {
      const s = s0 + (j - (n - 1) / 2) * kp, p = at(s), a = ang(s);
      const sw = 1 - Math.pow((j - (n - 1) / 2) / ((n + 1) / 2), 2) * .35;
      const t = el('g', { transform: `translate(${p.x.toFixed(1)} ${p.y.toFixed(1)}) rotate(${(a + 90 - 14).toFixed(1)})` }, root);
      el('ellipse', { cx: 6, cy: 8, rx: r * 1.9 * sw, ry: kp * 0.62, fill: o.shadow }, t);
      el('ellipse', { cx: 0, cy: 0, rx: r * 1.9 * sw, ry: kp * 0.62, fill: j % 2 ? o.c2 : o.c1, stroke: o.c1, 'stroke-width': 3 }, t);
      el('ellipse', { cx: -r * 0.5, cy: -kp * 0.18, rx: r * 0.6, ry: kp * 0.17, fill: o.hi, opacity: .6 }, t);
    }
  }
  probe.remove();
}
