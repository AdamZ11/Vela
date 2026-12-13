// Vela – bemutatkozó oldal: animációk és a legfrissebb kiadások.
(() => {
  'use strict';
  const nyugodt = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // ---------- fejléc görgetéskor ----------
  const fejlec = document.getElementById('fejlec');
  const fejlecAllapot = () => fejlec.classList.toggle('gorgetve', scrollY > 24);
  addEventListener('scroll', fejlecAllapot, { passive: true });
  fejlecAllapot();

  // ---------- megjelenés görgetésre (lépcsőzetesen) ----------
  const figyelo = new IntersectionObserver((bejegyzesek) => {
    for (const b of bejegyzesek) {
      if (!b.isIntersecting) continue;
      b.target.classList.add('lathato');
      figyelo.unobserve(b.target);
    }
  }, { threshold: 0.12, rootMargin: '0px 0px -40px 0px' });
  const csoportok = new Map();
  document.querySelectorAll('.reveal').forEach((el) => {
    const szulo = el.parentElement;
    const i = csoportok.get(szulo) ?? 0;
    csoportok.set(szulo, i + 1);
    el.style.setProperty('--kesl', `${Math.min(i, 6) * 0.08}s`);
    figyelo.observe(el);
  });

  // ---------- háttér: lassan hullámzó spektrumszalagok ----------
  const vaszon = document.getElementById('spektrum');
  const ctx = vaszon.getContext('2d');
  const szinek = ['240,196,106', '245,144,107', '236,111,155', '167,139,250'];
  let sz = 0, m = 0, dpr = 1;
  const meretez = () => {
    dpr = Math.min(devicePixelRatio || 1, 1.5);
    sz = vaszon.width = innerWidth * dpr;
    m = vaszon.height = innerHeight * dpr;
  };
  meretez();
  addEventListener('resize', meretez);
  let gorgetes = 0;
  addEventListener('scroll', () => { gorgetes = scrollY; }, { passive: true });
  const rajzol = (t) => {
    ctx.clearRect(0, 0, sz, m);
    ctx.globalCompositeOperation = 'lighter';
    const elhalvanyul = Math.max(0.35, 1 - gorgetes / (innerHeight * 1.6));
    szinek.forEach((szin, i) => {
      const alap = m * (0.62 + i * 0.07) - gorgetes * dpr * 0.15;
      const amp = m * (0.07 + i * 0.015);
      const seb = t * 0.00012 * (1 + i * 0.25);
      ctx.beginPath();
      ctx.moveTo(0, m);
      for (let x = 0; x <= sz; x += 18 * dpr) {
        const u = x / sz;
        const y = alap
          + Math.sin(u * 3.2 + seb * 6 + i) * amp
          + Math.sin(u * 7.5 - seb * 9 + i * 2) * amp * 0.35;
        ctx.lineTo(x, y);
      }
      ctx.lineTo(sz, m);
      ctx.closePath();
      const g = ctx.createLinearGradient(0, alap - amp * 1.5, 0, m);
      g.addColorStop(0, `rgba(${szin},${0.085 * elhalvanyul})`);
      g.addColorStop(0.5, `rgba(${szin},${0.025 * elhalvanyul})`);
      g.addColorStop(1, 'rgba(0,0,0,0)');
      ctx.fillStyle = g;
      ctx.fill();
    });
    ctx.globalCompositeOperation = 'source-over';
  };
  if (nyugodt) rajzol(0);
  else {
    let lathato = true;
    document.addEventListener('visibilitychange', () => { lathato = !document.hidden; if (lathato) requestAnimationFrame(hurok); });
    const hurok = (t) => { if (!lathato) return; rajzol(t); requestAnimationFrame(hurok); };
    requestAnimationFrame(hurok);
  }

  // ---------- lejátszó: hullámforma, idő, döntés ----------
  const hullam = document.getElementById('hullam');
  const savok = 64;
  let mag = 7;
  const veletlen = () => { mag = (mag * 9301 + 49297) % 233280; return mag / 233280; };
  for (let i = 0; i < savok; i++) {
    const u = i / savok;
    const burkolo = 0.35 + 0.65 * Math.sin(Math.PI * Math.min(1, u * 1.15));
    const h = Math.max(8, (0.3 + veletlen() * 0.7) * burkolo * 100);
    const s = document.createElement('i');
    s.style.height = `${h}%`;
    s.style.backgroundPosition = `${(i / savok) * 100}% 0`;
    hullam.appendChild(s);
  }
  const savElemek = [...hullam.children];
  const ido = document.getElementById('ido-most');
  const hossz = 258; // 4:18
  let pozicio = 102;
  const frissit = () => {
    const resz = pozicio / hossz;
    savElemek.forEach((s, i) => s.classList.toggle('elhangzott', i / savok < resz));
    ido.textContent = `${Math.floor(pozicio / 60)}:${String(Math.floor(pozicio % 60)).padStart(2, '0')}`;
  };
  frissit();
  if (!nyugodt) setInterval(() => { pozicio = pozicio >= hossz ? 0 : pozicio + 1; frissit(); }, 1000);

  const lejatszo = document.getElementById('lejatszo');
  if (!nyugodt && matchMedia('(pointer: fine)').matches) {
    const kep = lejatszo.parentElement;
    kep.addEventListener('pointermove', (e) => {
      const r = kep.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width - 0.5;
      const y = (e.clientY - r.top) / r.height - 0.5;
      lejatszo.style.transform = `perspective(1000px) rotateY(${x * 10}deg) rotateX(${-y * 10}deg)`;
    });
    kep.addEventListener('pointerleave', () => { lejatszo.style.transform = ''; });
  }

  // ---------- kártyák: a kurzort követő fény ----------
  document.querySelectorAll('.kartya').forEach((k) => {
    k.addEventListener('pointermove', (e) => {
      const r = k.getBoundingClientRect();
      k.style.setProperty('--mx', `${e.clientX - r.left}px`);
      k.style.setProperty('--my', `${e.clientY - r.top}px`);
    });
  });

  // ---------- számlálók ----------
  const szamFigyelo = new IntersectionObserver((bejegyzesek) => {
    for (const b of bejegyzesek) {
      if (!b.isIntersecting) continue;
      szamFigyelo.unobserve(b.target);
      const el = b.target;
      const cel = Number(el.dataset.cel);
      const elo = el.dataset.elotag ?? '';
      const uto = el.dataset.utotag ?? '';
      if (nyugodt || cel === 0) { el.textContent = `${elo}${cel}${uto}`; continue; }
      const kezd = performance.now();
      const lep = (t) => {
        const p = Math.min(1, (t - kezd) / 1600);
        const k = 1 - Math.pow(1 - p, 4);
        el.textContent = `${elo}${Math.round(cel * k)}${uto}`;
        if (p < 1) requestAnimationFrame(lep);
      };
      requestAnimationFrame(lep);
    }
  }, { threshold: 0.6 });
  document.querySelectorAll('.szam').forEach((el) => szamFigyelo.observe(el));

  // ---------- terminál: gépelés ----------
  const sorok = [
    ['p', 'git clone https://github.com/AdamZ11/Vela.git'],
    ['p', 'cd Vela/deploy && cp .env.example .env'],
    ['m', '# a .env-ben: zenei mappa, adatbázis-jelszó'],
    ['p', 'docker compose pull server'],
    ['p', 'docker compose up -d'],
    ['k', '✔ db       Healthy'],
    ['k', '✔ server   Started'],
    ['m', '# böngészőben: http://<gép>:8080 → első admin'],
  ];
  const kod = document.querySelector('#terminal code');
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const sorHtml = ([fajta, szoveg], db = szoveg.length) => {
    const resz = esc(szoveg.slice(0, db));
    if (fajta === 'p') return `<span class="prompt">$</span> ${resz}`;
    if (fajta === 'm') return `<span class="megj">${resz}</span>`;
    return `<span class="kesz">${resz}</span>`;
  };
  const teljes = () => { kod.innerHTML = sorok.map((s) => sorHtml(s)).join('\n') + '\n<span class="prompt">$</span> <span class="kurzor"></span>'; };
  if (nyugodt) teljes();
  else {
    const termFigyelo = new IntersectionObserver(async (bejegyzesek) => {
      if (!bejegyzesek.some((b) => b.isIntersecting)) return;
      termFigyelo.disconnect();
      const kesz = [];
      const var_ = (ms) => new Promise((r) => setTimeout(r, ms));
      for (const sor of sorok) {
        if (sor[0] === 'p') {
          for (let i = 0; i <= sor[1].length; i++) {
            kod.innerHTML = [...kesz, sorHtml(sor, i)].join('\n') + '<span class="kurzor"></span>';
            await var_(22 + Math.random() * 38);
          }
          await var_(380);
        } else {
          await var_(sor[0] === 'k' ? 520 : 200);
        }
        kesz.push(sorHtml(sor));
        kod.innerHTML = kesz.join('\n') + '<span class="kurzor"></span>';
      }
      teljes();
    }, { threshold: 0.4 });
    termFigyelo.observe(document.getElementById('terminal'));
  }

  // ---------- legfrissebb kiadások a GitHubról ----------
  const minta = {
    windows: { cimke: /^(?:windows-)?v(\d[\w.-]*)$/, fajl: /^Vela-Setup-.*\.exe$/ },
    android: { cimke: /^android-v(\d[\w.-]*)$/, fajl: /\.apk$/ },
    server: { cimke: /^server-v(\d[\w.-]*)$/, fajl: null },
  };
  fetch('https://api.github.com/repos/AdamZ11/Vela/releases?per_page=30', { headers: { Accept: 'application/vnd.github+json' } })
    .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
    .then((kiadasok) => {
      document.querySelectorAll('[data-kiadas]').forEach((kartya) => {
        const m = minta[kartya.dataset.kiadas];
        const jo = kiadasok.filter((x) => !x.draft && !x.prerelease && m.cimke.test(x.tag_name));
        // A régi, „v…” címkéjű Windows-kiadás csak a 0.1.2-es frissítőnek kell: a saját címke az elsőbb.
        const k = jo.find((x) => x.tag_name.startsWith(`${kartya.dataset.kiadas}-`)) ?? jo[0];
        if (!k) return;
        const verzio = k.tag_name.match(m.cimke)[1];
        const datum = new Date(k.published_at).toLocaleDateString('hu-HU', { year: 'numeric', month: 'long', day: 'numeric' });
        kartya.querySelector('[data-verzio]').textContent = `${verzio} · ${datum}`;
        const link = kartya.querySelector('[data-link]');
        const fajl = m.fajl && k.assets.find((a) => m.fajl.test(a.name));
        link.href = fajl ? fajl.browser_download_url : k.html_url;
        if (fajl) link.title = `${fajl.name} · ${(fajl.size / 1048576).toFixed(1)} MB`;
      });
    })
    .catch(() => { /* marad a kiadások oldalára mutató link */ });
})();
