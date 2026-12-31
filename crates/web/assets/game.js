// The clove game: turn the mark so that the petal of the right colour catches each drop.
// It stores nothing. The best score is gone when the page is closed.
"use strict";
(() => {
  const canvas = document.getElementById("game");
  if (!canvas) return;
  const g = canvas.getContext("2d");
  const menu = document.getElementById("menu");
  const start = document.getElementById("start");
  const points = document.getElementById("points");
  const best = document.getElementById("best");
  const said = document.getElementById("said");
  const COLOURS = ["#ffb020", "#ff6b4a", "#6a5cff", "#19b38a"];
  const EDGE = 62;
  // The mark, as in logo.svg, around its own middle.
  const MARK = new Path2D("M11.79 0C11.79 1.54 12.66 3.23 13.12 5.43C13.58 7.64 13.29 10.21 11.75 11.75C10.21 13.29 7.64 13.58 5.43 13.12C3.23 12.66 1.54 11.79 0 11.79C-1.54 11.79 -3.23 12.66 -5.43 13.12C-7.64 13.58 -10.21 13.29 -11.75 11.75C-13.29 10.21 -13.58 7.64 -13.12 5.43C-12.66 3.23 -11.79 1.54 -11.79 0C-11.79 -1.54 -12.66 -3.23 -13.12 -5.43C-13.58 -7.64 -13.29 -10.21 -11.75 -11.75C-10.21 -13.29 -7.64 -13.58 -5.43 -13.12C-3.23 -12.66 -1.54 -11.79 0 -11.79C1.54 -11.79 3.23 -12.66 5.43 -13.12C7.64 -13.58 10.21 -13.29 11.75 -11.75C13.29 -10.21 13.58 -7.64 13.12 -5.43C12.66 -3.23 11.79 -1.54 11.79 0ZM0 -4.6a4.6 4.6 0 1 0 0 9.2a4.6 4.6 0 1 0 0 -9.2Z");

  let state = "ready", turn = 0, angle = 0, drops = [], sparks = [], score = 0, top = 0, wait = 0, last = 0;
  let scale = 1, wide = 240, high = 240;

  // The canvas fills the window under the top. The shorter side decides how large the clove is.
  const fit = () => {
    const pixels = Math.min(window.devicePixelRatio || 1, 2);
    const w = canvas.clientWidth, h = canvas.clientHeight;
    canvas.width = Math.round(w * pixels);
    canvas.height = Math.round(h * pixels);
    const size = Math.min(1.6, Math.max(0.5, Math.min(w, h) / 460));
    scale = size * pixels;
    wide = w / size / 2;
    high = h / size / 2;
  };
  // Where drops begin. Not further on a wide screen, or they would be too fast to follow.
  const far = (side) => Math.min(330, (side % 2 ? wide : high) + 14);

  // A different shape for each colour, for people who cannot tell the colours apart.
  const shape = (n, size) => {
    g.beginPath();
    if (n === 0) g.arc(0, 0, size, 0, 7);
    else {
      const corners = [0, 3, 4, 6][n], from = n === 2 ? Math.PI / 4 : -Math.PI / 2;
      for (let k = 0; k < corners; k++) {
        const a = from + (k * 2 * Math.PI) / corners;
        g.lineTo(Math.cos(a) * size * 1.25, Math.sin(a) * size * 1.25);
      }
      g.closePath();
    }
    g.fill();
  };

  // Sides: 0 is above, 1 right, 2 below, 3 left. Petal n is at side n + turn.
  const petal = (side) => (((side - turn) % 4) + 4) % 4;

  const add = () => {
    const sides = score < 8 ? 1 : score < 20 ? 2 : 4;
    const side = sides === 2 ? [0, 2][Math.floor(Math.random() * 2)] : Math.floor(Math.random() * sides);
    drops.push({ side, colour: Math.floor(Math.random() * 4), way: 0 });
  };

  const end = () => {
    state = "over";
    top = Math.max(top, score);
    best.textContent = top;
    said.textContent = `${score} ${score === 1 ? "drop" : "drops"} caught. ` +
      (score < 10 ? "Every clove starts as a bud." : score < 30 ? "Smells good!" : "You are a true spice trader.");
    start.textContent = "Play again";
    menu.hidden = false;
    start.focus({ preventScroll: true });
  };

  const step = (time) => {
    // Drops get faster, but always leave time for two turns.
    const quick = 1 / Math.max(0.95, 2.3 - score * 0.035);
    wait -= time;
    if (wait <= 0) {
      add();
      wait = Math.max(0.62, 1.5 - score * 0.022);
    }
    for (const d of drops) d.way += time * quick;
    // The drop that came first is the one that arrives first.
    while (drops.length && drops[0].way >= 1) {
      const d = drops.shift();
      const good = petal(d.side) === d.colour;
      const a = d.side * (Math.PI / 2) - Math.PI / 2;
      for (let k = 0; k < 10; k++) {
        const to = a + (Math.random() - 0.5) * 2.4, speed = 60 + Math.random() * 120;
        sparks.push({ x: Math.cos(a) * EDGE, y: Math.sin(a) * EDGE, dx: Math.cos(to) * speed, dy: Math.sin(to) * speed, life: 0.5, colour: COLOURS[d.colour] });
      }
      if (!good) return end();
      score++;
      points.textContent = score;
    }
  };

  const draw = () => {
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.clearRect(0, 0, canvas.width, canvas.height);
    g.setTransform(scale, 0, 0, scale, canvas.width / 2, canvas.height / 2);
    for (const d of drops) {
      const a = d.side * (Math.PI / 2) - Math.PI / 2;
      const from = far(d.side), at = from - (from - EDGE) * d.way;
      g.save();
      g.globalAlpha = Math.min(1, d.way * 8);
      g.translate(Math.cos(a) * at, Math.sin(a) * at);
      g.fillStyle = COLOURS[d.colour];
      shape(d.colour, 13);
      g.restore();
    }
    g.save();
    // The petals of the mark are in its corners. Here one of them has to be above.
    g.rotate(angle * (Math.PI / 2));
    for (let n = 0; n < 4; n++) {
      g.save();
      g.rotate(n * (Math.PI / 2));
      g.beginPath();
      g.moveTo(0, 0);
      g.lineTo(-90, -90);
      g.lineTo(90, -90);
      g.closePath();
      g.clip();
      g.rotate(Math.PI / 4);
      g.scale(3.7, 3.7);
      g.fillStyle = COLOURS[n];
      g.fill(MARK, "evenodd");
      g.restore();
      g.save();
      g.rotate(n * (Math.PI / 2));
      g.translate(0, -38);
      g.fillStyle = "#fff";
      shape(n, 7);
      g.restore();
    }
    g.restore();
    for (const s of sparks) {
      g.globalAlpha = Math.max(0, s.life * 2);
      g.fillStyle = s.colour;
      g.fillRect(s.x - 2.5, s.y - 2.5, 5, 5);
    }
    g.globalAlpha = 1;
  };

  const frame = (now) => {
    // After a pause, such as another tab, nothing jumps.
    const time = Math.min(0.05, (now - last) / 1000);
    last = now;
    if (state === "play") step(time);
    angle += (turn - angle) * Math.min(1, time * 22);
    for (const s of sparks) { s.x += s.dx * time; s.y += s.dy * time; s.life -= time; }
    sparks = sparks.filter((s) => s.life > 0);
    draw();
    if (state === "play" || sparks.length || Math.abs(turn - angle) > 0.002) requestAnimationFrame(frame);
    else running = false;
  };
  let running = false;
  const run = () => {
    if (running) return;
    running = true;
    last = performance.now();
    requestAnimationFrame(frame);
  };

  const play = () => {
    state = "play";
    drops = []; score = 0; wait = 0.2;
    points.textContent = "0";
    menu.hidden = true;
    canvas.focus({ preventScroll: true });
    run();
  };
  const rotate = (by) => {
    if (state !== "play") return;
    turn += by;
  };

  start.addEventListener("click", play);
  canvas.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    const box = canvas.getBoundingClientRect();
    rotate(e.clientX - box.left < box.width / 2 ? -1 : 1);
  });
  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || /^(INPUT|A)$/.test(e.target.tagName)) return;
    const by = { ArrowLeft: -1, a: -1, ArrowRight: 1, d: 1, " ": 1 }[e.key];
    if (!by) return;
    // On the button, the space bar already means a click.
    if (state !== "play") {
      if (e.key === " " && e.target !== start && !e.repeat) { e.preventDefault(); play(); }
      return;
    }
    e.preventDefault();
    if (!e.repeat) rotate(by);
  });
  window.addEventListener("resize", () => { fit(); draw(); });
  start.hidden = false;
  fit();
  draw();
})();
