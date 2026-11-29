<script lang="ts">
  import { tick } from 'svelte';
  import { fade } from 'svelte/transition';
  import { api } from '$lib/api';
  import { catalog, loadCatalog } from '$lib/catalog.svelte';
  import { getDetail } from '$lib/discover/details';
  import { motionOn } from '$lib/motion';
  import { session } from '$lib/session.svelte';
  import type { Card, ExtCard } from '$lib/types';
  import Logo from './Logo.svelte';

  // Экскурсия «Монтаж» (выбор владельца 29.11, макет 5UiEzCcvyjQfekrYHhCtp1, вариант A): ролик из семи сцен по 6,5 с.
  // Слева крупный текст выезжает строками, справа под углом - живой кусок Nova из постеров и кадров этой библиотеки
  // (и подборок IMDb, если своих мало): интерфейс собирается, курсор нажимает, печатается запрос, друзья приходят в
  // комнату. Между сценами старая расходится слоями (текст быстрее экрана), новая въезжает справа. Никуда не переходит.
  // Полоски сверху - ход; нажатие справа - дальше, слева - назад, удержание и пробел - пауза; стрелки, Esc.
  // Запуск: после знакомства и событием `nova-tour` (профиль → «Экскурсия»).
  type Art = { poster: string | null; backdrop: string | null; title: string; match: number | null; genres: string[]; year: number | null; runtime: number | null };
  const SCENES = 7;
  const DUR = 6500;
  const TEXT = [
    { k: 'Главная', h: ['Каждый вечер', '- новое кино'], p: 'Свежее на Nova, то, что вы отметили, и популярное в мире. Продолжите с того же места на любом устройстве.' },
    { k: 'Подбор', h: ['Скажите,', 'что хочется'], p: 'Напишите словами или нажмите настроение - Nova подберёт фильмы и покажет, насколько они совпадают с вашим вкусом.' },
    { k: 'Смотреть вместе', h: ['Кино с друзьями', '- даже на расстоянии'], p: 'Создайте комнату и позовите друзей - приглашение придёт им в чат. Пауза, перемотка и следующая серия - у всех сразу.' },
    { k: 'В комнате', h: ['Смеяться', 'в одном месте'], p: 'Голос, чат с отметкой времени, реакции прямо на кадре и голосование - что смотрим дальше.' },
    { k: 'Оценки', h: ['Ваше мнение', 'учитывается'], p: 'Поставьте звёзды, напишите пару слов и посмотрите, что думают друзья. Чем больше оценок, тем точнее подбор.' },
    { k: 'Профиль', h: ['Ваша история', 'кино'], p: 'Часы, любимые жанры, значки и год по месяцам. Сами решаете, кто это видит.' }
  ];
  const ASK = 'что-то лёгкое и смешное на вечер';
  const CHIPS = ['Смешное', 'Уютное', 'Недолго', 'С друзьями', 'Напряжённое', 'Красивое'];
  const LIT = [2300, 0, 2600, 2900, 0, 0];
  const FRIENDS = [
    { a: 'А', n: 'Аня', was: 'в сети', now: 'в комнате · говорит', done: 'Позвана ✓', at: 2600, c: 'b' },
    { a: 'М', n: 'Макс', was: 'был час назад', now: 'в комнате', done: 'Позван ✓', at: 3500, c: 'c' },
    { a: 'Л', n: 'Лиза', was: 'в сети', now: 'в комнате', done: 'Позвана ✓', at: 4400, c: 'd' }
  ];
  const NUMS: [number, string][] = [[214, 'часов'], [96, 'фильмов'], [380, 'серий'], [41, 'отзыв']];
  const BARS = [30, 45, 38, 62, 50, 70, 44, 80, 66, 92, 74, 100];

  let open = $state(false);
  let cur = $state(0);
  let progress = $state(0);
  let paused = $state(false);
  let pool = $state<ExtCard[]>([]);
  // Кадры фильмов ленты: в списке их нет, берём из подробностей (как герой главной).
  let extShots = $state<Art[]>([]);
  let root = $state<HTMLElement>();
  // Состояние живых экранов сцены
  let typed = $state('');
  let lit = $state<boolean[]>([]);
  let invited = $state<boolean[]>([]);
  let inRoom = $state<boolean[]>([]);
  let counts = $state<number[]>([0, 0, 0, 0]);
  let wall = $state<{ src: string; gx: number; gy: number; fx: number; fy: number; fr: number; dl: number }[]>([]);
  let pw = $state(0);
  const moving = $derived(motionOn());

  const own = $derived<Art[]>((catalog.items ?? []).map((c: Card) => ({ poster: c.posterLarge ?? c.poster, backdrop: c.backdrop ?? c.backdropSmall, title: c.title, match: c.matchPct, genres: c.genres, year: c.year, runtime: c.runtime })));
  const ext = $derived<Art[]>(pool.map((e) => ({ poster: e.poster, backdrop: null, title: e.title, match: null, genres: e.genres, year: e.year, runtime: null })));
  // Каждая сцена - другой фильм: свои кадры чередуются с кадрами ленты, один фильм не повторяется.
  const shots = $derived.by(() => {
    const mine = own.filter((a, i, all) => a.backdrop && all.findIndex((b) => b.title === a.title) === i);
    const out: Art[] = [];
    for (let i = 0; i < Math.max(mine.length, extShots.length); i++) {
      if (mine[i]) out.push(mine[i]);
      if (extShots[i] && !out.some((a) => a.title === extShots[i].title)) out.push(extShots[i]);
    }
    return out;
  });
  const posters = $derived([...own, ...ext].filter((a, i, all) => a.poster && all.findIndex((b) => b.poster === a.poster) === i));
  const shot = (i: number) => (shots.length ? shots[i % shots.length] : null);
  const poster = (i: number) => (posters.length ? posters[i % posters.length].poster : null);
  const bg = (src: string | null | undefined) => (src ? `url("${src}")` : undefined);
  const comedy = $derived.by(() => {
    const funny = posters.filter((a) => a.genres.some((g) => /комед|comedy/i.test(g)));
    return [...funny, ...posters.filter((a) => !funny.includes(a))].slice(0, 5);
  });
  const rated = $derived(posters.find((a) => a.match != null && a.match >= 70) ?? posters[3] ?? posters[0] ?? null);
  const feat = $derived(shot(0));
  const room = $derived(shot(2) ?? feat);
  const roomPoster = $derived(own.find((a) => a.backdrop === room?.backdrop)?.poster ?? poster(2));
  const next = $derived(posters[5] ?? posters[0] ?? null);
  const me = $derived((session.me?.user.name ?? 'Вы').slice(0, 1).toUpperCase());

  $effect(() => {
    const start = () => {
      void loadCatalog();
      if (!pool.length) api<{ rows: { items: ExtCard[] }[] }>('/api/discover').then((r) => { pool = r.rows.flatMap((row) => row.items).slice(0, 40); loadShots(); }, () => {});
      else if (!extShots.length) loadShots();
      open = true;
      show(0);
    };
    window.addEventListener('nova-tour', start);
    return () => window.removeEventListener('nova-tour', start);
  });

  // Кадры восьми фильмов ленты (у фильмов с сервиса кадр уже есть).
  function loadShots() {
    const picks = pool.filter((e, i, all) => !e.local && all.findIndex((b) => b.id === e.id) === i).slice(0, 8);
    for (const e of picks)
      getDetail(e.id).then((d) => {
        const src = d.backdrop ?? d.gallery?.[0] ?? null;
        if (src && !extShots.some((a) => a.backdrop === src)) extShots = [...extShots, { poster: d.posterLarge ?? e.poster, backdrop: src, title: e.title, match: null, genres: e.genres, year: e.year, runtime: d.runtime }];
      }, () => {});
  }

  // Пока открыта - страница под ней не прокручивается.
  $effect(() => {
    if (!open) return;
    document.documentElement.classList.add('ob-lock');
    return () => document.documentElement.classList.remove('ob-lock');
  });

  // События сцены - по её собственному времени: пауза останавливает и их.
  let events: { at: number; fn: () => void }[] = [];
  const at = (ms: number, fn: () => void) => events.push({ at: moving ? ms : 0, fn });
  let startedAt = 0;
  let seq = 0;
  let pausedAt = 0;

  function show(i: number) {
    if (paused) hold(false);
    cur = Math.max(0, Math.min(SCENES - 1, i));
    startedAt = performance.now();
    progress = 0;
    events = [];
    typed = '';
    lit = CHIPS.map(() => false);
    invited = FRIENDS.map(() => false);
    inRoom = FRIENDS.map(() => false);
    counts = NUMS.map(() => 0);
    if (cur === 1) {
      for (let k = 1; k <= ASK.length; k++) at(900 + k * 45, () => (typed = ASK.slice(0, k)));
      LIT.forEach((ms, k) => ms && at(ms, () => (lit[k] = true)));
    }
    if (cur === 2) FRIENDS.forEach((f, k) => { at(f.at, () => (invited[k] = true)); at(f.at + 600, () => (inRoom[k] = true)); });
    if (cur === 5) at(1000, countUp);
    if (cur === SCENES - 1) buildWall();
    const token = ++seq;
    void tick().then(() => token === seq && planCursor());
  }

  function countUp() {
    const t0 = performance.now();
    const step = (t: number) => {
      const p = moving ? Math.min(1, (t - t0) / 1200) : 1;
      counts = NUMS.map(([n]) => Math.round(n * (1 - (1 - p) ** 3)));
      if (p < 1 && open && cur === 5) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  // Финал: стена постеров на весь экран, постеры слетаются со всех сторон.
  function buildWall() {
    const list = posters.map((a) => a.poster!).filter(Boolean);
    if (!list.length) return (wall = []);
    const W = innerWidth, H = innerHeight, cols = W < 640 ? 4 : 9;
    const w = W / cols, h = w * 1.5, rows = Math.ceil(H / h) + 1;
    pw = w * 0.94;
    wall = Array.from({ length: cols * rows }, (_, k) => {
      const col = k % cols, row = Math.floor(k / cols), a = k * 2.399, R = Math.max(W, H) * (0.7 + (k % 3) * 0.15);
      const gx = (col - (cols - 1) / 2) * w, gy = (row - (rows - 1) / 2) * h;
      return { src: list[(k * 7) % list.length], gx, gy, fx: Math.cos(a) * R, fy: Math.sin(a) * R, fr: ((k % 5) - 2) * 16, dl: Math.hypot(gx, gy) / Math.max(W, H) * 1.1 + (k % 5) * 0.05 };
    });
  }

  // Курсор: к каждой цели [data-click] по очереди; координаты - по разметке, transform влёта не сбивает.
  function planCursor() {
    const scene = root?.querySelector<HTMLElement>(`.scene[data-scene="${cur}"]:not(.out)`);
    const ui = scene?.querySelector<HTMLElement>('.ui');
    const pointer = scene?.querySelector<HTMLElement>('.cur');
    if (!ui || !pointer || !moving) return;
    const targets = [...scene!.querySelectorAll<HTMLElement>('[data-click]')].sort((a, b) => +a.dataset.click! - +b.dataset.click!);
    if (!targets.length) return;
    const spot = (n: HTMLElement): [number, number] => {
      let x = 0, y = 0;
      for (let e: HTMLElement | null = n; e && e !== ui; e = e.offsetParent as HTMLElement | null) { x += e.offsetLeft; y += e.offsetTop; }
      return [x + n.offsetWidth * 0.5, y + n.offsetHeight * 0.6];
    };
    const T = (p: [number, number]) => `translate(${p[0]}px, ${p[1]}px)`;
    let pos: [number, number] = [ui.offsetWidth * 0.82, ui.offsetHeight * 0.95];
    pointer.style.transform = T(pos);
    at(1300, () => pointer.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 300, fill: 'forwards' }));
    for (const t of targets) {
      const ms = +t.dataset.click!;
      at(ms - 700, () => { const to = spot(t); pointer.animate([{ transform: T(pos) }, { transform: T(to) }], { duration: 650, easing: 'cubic-bezier(.3,.7,.2,1)', fill: 'forwards' }); pos = to; });
      at(ms, () => {
        for (const [el, cls] of [[pointer, 'tap'], [t, 'pressed']] as const) { el.classList.remove(cls); void el.offsetWidth; el.classList.add(cls); }
      });
    }
    at(+targets.at(-1)!.dataset.click! + 900, () => pointer.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 400, fill: 'forwards' }));
  }

  // Ход сцены - по кадрам, пауза сдвигает начало.
  $effect(() => {
    if (!open) return;
    let raf = 0;
    const loop = (t: number) => {
      if (!paused && !document.hidden) {
        const el = t - startedAt;
        if (events.length) {
          const due = events.filter((e) => e.at <= el);
          if (due.length) { events = events.filter((e) => e.at > el); due.forEach((e) => e.fn()); }
        }
        if (cur < SCENES - 1) {
          progress = Math.min(1, el / DUR);
          if (el >= DUR) show(cur + 1);
        } else progress = 1;
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  });

  function close() {
    events = [];
    open = false;
    paused = false;
  }
  // Пауза держит и CSS-анимации, и движение курсора.
  let held: Animation[] = [];
  function hold(on: boolean) {
    if (on && !paused) {
      paused = true;
      pausedAt = performance.now();
      held = (root?.getAnimations({ subtree: true }) ?? []).filter((a) => a.playState === 'running');
      held.forEach((a) => a.pause());
    } else if (!on && paused) {
      paused = false;
      startedAt += performance.now() - pausedAt;
      held.forEach((a) => a.play());
      held = [];
    }
  }
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let pressedLong = false;
  function down() {
    pressedLong = false;
    clearTimeout(holdTimer);
    holdTimer = setTimeout(() => { pressedLong = true; hold(true); }, 220);
  }
  function up(go: number) {
    clearTimeout(holdTimer);
    if (pressedLong) hold(false);
    else if (go < 0) show(cur - 1);
    else if (cur < SCENES - 1) show(cur + 1);
    pressedLong = false;
  }
  function leaveZone() {
    clearTimeout(holdTimer);
    if (pressedLong) hold(false);
  }
  function key(e: KeyboardEvent) {
    if (!open) return;
    if (e.key === 'ArrowRight') show(cur + 1);
    else if (e.key === 'ArrowLeft') show(cur - 1);
    else if (e.key === 'Escape') close();
    else if (e.key === ' ') hold(!paused);
    else return;
    e.preventDefault();
  }

  // Уходящая сцена расходится слоями (стили `.out`), под ней уже въезжает новая.
  function leave(node: Element) {
    node.classList.add('out');
    node.setAttribute('inert', '');
    return { duration: moving ? 900 : 0 };
  }
</script>

<svelte:window onkeydown={key} />

{#snippet uitop(on: string)}
  <div class="uitop"><img src="/logo.svg" alt="" />{#each ['Главная', 'Подбор', 'Каталог', 'Подборки'] as t (t)}{#if t === on}<b>{t}</b>{:else}<span>{t}</span>{/if}{/each}<i class="av d me">{me}</i></div>
{/snippet}
{#snippet star(f: string)}
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3 6.1 20.6l1.3-6.6L2.5 9.4l6.6-.8z" fill="#ffffff26" />{#if f}<path class="f" d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3 6.1 20.6l1.3-6.6L2.5 9.4l6.6-.8z" fill="#fff" clip-path={f === 'h' ? 'inset(0 50% 0 0)' : undefined} />{/if}</svg>
{/snippet}
{#snippet pointer()}
  <div class="cur" aria-hidden="true"><svg viewBox="0 0 24 24"><path d="M4 2l15 9.5-6.6 1.3L16 20l-2.8 1.3-3.6-7.3L4 18.5z" fill="#fff" stroke="#000" stroke-width="1.2" stroke-linejoin="round" /></svg></div>
{/snippet}

{#if open}
  <div class="tr" class:still={!moving} class:paused bind:this={root} role="dialog" aria-modal="true" aria-label="Экскурсия по Nova" transition:fade={{ duration: moving ? 400 : 0 }}>
    {#key cur}
      <div class="scene" class:fin={cur === SCENES - 1} data-scene={cur} out:leave>
        {#if cur < SCENES - 1}
          {@const t = TEXT[cur]}
          {@const art = shot(cur === 3 ? 2 : cur)}
          <div class="bd" class:none={!art} style:background-image={bg(art?.backdrop)}></div>
          <div class="shade"></div>
          <div class="big" aria-hidden="true">{String(cur + 1).padStart(2, '0')}</div>
          <div class="txt">
            <div class="kick"><span class="n">{String(cur + 1).padStart(2, '0')}</span>{t.k}</div>
            <h2><span class="ln"><span style:--d={0}>{t.h[0]}</span></span> <span class="ln"><span style:--d={1}>{t.h[1]}</span></span></h2>
            <p class="fade" style:--d={0.75}>{t.p}</p>
          </div>
          <div class="tilt" aria-hidden="true">
            {#if cur === 0}
              <div class="ui u-home">
                {@render uitop('Главная')}
                <div class="hero rise" style:--d={0.5} style:background-image={bg(feat?.backdrop)}><div class="t"><strong class="fade" style:--d={0.9}>{feat?.title ?? 'Nova'}</strong><div class="row fade" style:--d={1.1}><span class="cap w" data-click="2800">▶ Смотреть</span><span class="cap">+ Хочу</span></div></div></div>
                <h4 class="fade" style:--d={1.3}>Продолжить просмотр</h4>
                <div class="cw">{#each [1, 2, 3] as n, k (n)}<div class="rise" style:--d={1.4 + k * 0.12} style:--p={[0.62, 0.3, 0.85][k]} style:background-image={bg(shot(n)?.backdrop)}></div>{/each}</div>
                <h4 class="fade" style:--d={1.8}>Топ-10 Nova за неделю</h4>
                <div class="rowp">{#each { length: 7 } as _, k (k)}<div class="post rise" style:--d={1.9 + k * 0.08} style:background-image={bg(poster(k + 4))}></div>{/each}</div>
                {@render pointer()}
              </div>
            {:else if cur === 1}
              <div class="ui u-pick">
                {@render uitop('Подбор')}
                <h3 class="fade" style:--d={0.4}>Что посмотрим сегодня?</h3>
                <div class="field fade" style:--d={0.6}><span class="lens"></span><span>{typed}</span><i class="caret"></i></div>
                <div class="chips fade" style:--d={0.8}>{#each CHIPS as c, k (c)}<span class="cap" class:lit={lit[k]}>{c}</span>{/each}</div>
                <div class="fan">{#each comedy as a, k (k)}<div class="post" style:--k={k} style:--x="{(k - (comedy.length - 1) / 2) * 62}%" style:--r="{(k - (comedy.length - 1) / 2) * 7}deg" style:background-image={bg(a.poster)}><span class="m">{a.match ?? [96, 92, 99, 88, 90][k]}%</span></div>{/each}</div>
              </div>
            {:else if cur === 2}
              <div class="ui u-together">
                <div class="bdp" style:background-image={bg(room?.backdrop)}></div>
                <div class="card rise" style:--d={0.4}>
                  <div class="hd"><div class="post" style:background-image={bg(roomPoster)}></div><div><small>Комната</small><h5>{room?.title ?? 'Вечер кино'}</h5><span class="live"><i></i>Ждём друзей · начнём вместе</span></div></div>
                  <div class="lab fade" style:--d={0.9}>Позвать друзей</div>
                  <div class="who">
                    {#each FRIENDS as f, k (f.n)}
                      <div class="fade" style:--d={1 + k * 0.15}><span class="av {f.c}">{f.a}</span><span class="nm">{f.n}<small class:sw={inRoom[k]}>{inRoom[k] ? f.now : f.was}</small></span><span class="cap" class:w={k === 0} class:o={k > 0} class:sw={invited[k]} data-click={f.at}>{invited[k] ? f.done : 'Позвать'}</span></div>
                    {/each}
                  </div>
                  <div class="inv fade" style:--d={1.5}><span>Или ссылкой - откроется сразу в комнате</span><span class="cap o">Скопировать</span></div>
                </div>
                {@render pointer()}
              </div>
            {:else if cur === 3}
              <div class="ui u-room">
                <div class="vid" style:background-image={bg(room?.backdrop)}>
                  <div class="viewers"><span class="av d talk">{me}</span><span class="av b">А</span><span class="av c">М</span><span class="wave">{#each { length: 5 } as _, k (k)}<i style:--k={k}></i>{/each}</span></div>
                  {#each ['🍿', '😂', '❤️', '🤯', '👏'] as e, k (k)}<span class="emo" style:--k={k} style:--x="{[-30, -70, -10, -50, -90][k]}px">{e}</span>{/each}
                  <div class="seek"><i></i><span class="mk" style:left="44%">😂</span></div>
                </div>
                <div class="side">
                  <h6>Чат · 3 в зале</h6>
                  <div class="chat">
                    <div class="msg fade" style:--d={0.8}><span class="av b">А</span><p>Включаю, все тут?</p></div>
                    <div class="msg fade" style:--d={1.8}><span class="av c">М</span><p><span class="tm">1:12:40</span>вот это поворот</p></div>
                    <div class="msg fade" style:--d={2.8}><span class="av b">А</span><p>я так и знала 😂</p></div>
                  </div>
                  {#if next}<div class="q fade" style:--d={3.6}><div class="post" style:background-image={bg(next.poster)}></div><div><span>Дальше</span>{next.title}</div><span class="cap">👍 3</span></div>{/if}
                </div>
              </div>
            {:else if cur === 4}
              <div class="ui u-rate">
                <div class="post rise" style:--d={0.3} style:background-image={bg(rated?.poster)}></div>
                <div class="info">
                  <h5 class="fade" style:--d={0.6}>{rated?.title ?? 'Ваш фильм'}</h5>
                  <div class="meta fade" style:--d={0.7}>{[rated?.year, rated?.genres[0]?.toLowerCase()].filter(Boolean).join(' · ')}</div>
                  <div class="stars">{#each ['f', 'f', 'f', 'f', 'h'] as f, k (k)}<span style:--k={k}>{@render star(f)}</span>{/each}</div>
                  <div class="mine fade" style:--d={2.6}>Ваша оценка <b>4,5</b> · у друзей <b>4,7</b></div>
                  <div class="rv">
                    <div class="rise" style:--d={3}><span class="av b">А</span><span><b>Аня</b>Смотрела дважды, второй раз ещё лучше.</span><span class="sc">★ 5</span></div>
                    <div class="rise" style:--d={3.4}><span class="av c">М</span><span><b>Макс</b>Музыка вытягивает всё.</span><span class="sc">★ 4,5</span></div>
                  </div>
                </div>
              </div>
            {:else}
              <div class="ui u-prof">
                <div class="cover" style:background-image={bg(shot(4)?.backdrop)}></div>
                <div class="head"><span class="av d pop" style:--d={0.5}>А</span><div class="fade" style:--d={0.7}><strong>Аня</strong><small>Уровень 12 · Киноман</small></div></div>
                <div class="nums">{#each NUMS as [, l], k (l)}<div class="fade" style:--d={1 + k * 0.12}><b>{counts[k]}</b><span>{l}</span></div>{/each}</div>
                <div class="chart">{#each BARS as h, k (k)}<i style:--k={k} style:--h="{h}%"></i>{/each}</div>
                <div class="badges">{#each ['🎬', '🍿', '🌙'] as b, k (k)}<span class="pop" style:--d={2.6 + k * 0.25}>{b}</span>{/each}</div>
              </div>
            {/if}
          </div>
        {:else}
          <div class="swarm" style:--pw="{pw}px">{#each wall as w, k (k)}<div class="post" style:--gx="{w.gx}px" style:--gy="{w.gy}px" style:--fx="{w.fx}px" style:--fy="{w.fy}px" style:--fr="{w.fr}deg" style:--dl="{w.dl}s" style:background-image={bg(w.src)}></div>{/each}</div>
          <div class="vig"></div>
          <div class="mid">
            <span class="mark"><img src="/logo.svg" alt="" /></span>
            <h2><span class="ln"><span style:--d={14}>Приятного просмотра</span></span></h2>
            <p class="fade" style:--d={2.4}>Экскурсию можно повторить в профиле.</p>
            <button class="go fade" style:--d={2.7} onclick={close}>Начать смотреть</button>
          </div>
        {/if}
      </div>
    {/key}

    <div class="chrome">
      <div class="bars" aria-hidden="true">{#each { length: SCENES } as _, i (i)}<i style:--p={i < cur ? 1 : i === cur ? progress : 0}></i>{/each}</div>
      <div class="brand"><Logo /></div>
      <button class="close" onclick={close}>Закрыть <kbd>Esc</kbd></button>
      {#if cur < SCENES - 1}
        <div class="zones">
          <button aria-label="Назад" onpointerdown={down} onpointerup={() => up(-1)} onpointerleave={leaveZone}></button>
          <button aria-label="Дальше" onpointerdown={down} onpointerup={() => up(1)} onpointerleave={leaveZone}></button>
        </div>
        <span class="hint">{paused ? 'Пауза' : 'Нажмите справа - дальше, удерживайте - пауза'}</span>
      {/if}
    </div>
  </div>
{/if}

<style>
  .tr {
    position: fixed;
    inset: 0;
    z-index: 2300;
    overflow: hidden;
    background: #000;
    color: #fff;
    user-select: none;
    touch-action: manipulation;
    container: tour / inline-size;
    --ease: cubic-bezier(0.2, 0.8, 0.2, 1);
    --spring: cubic-bezier(0.34, 1.4, 0.5, 1);
    --top: max(18px, env(safe-area-inset-top));
    --side: max(22px, 4vw);
    perspective: 1600px;
  }
  /* ---------- рамка: полоски, знак, «Закрыть», зоны нажатия ---------- */
  .chrome { position: absolute; inset: 0; z-index: 20; pointer-events: none; }
  .chrome > * { pointer-events: auto; }
  .chrome::before { content: ''; position: absolute; inset: 0 0 auto; height: 150px; background: linear-gradient(#000c, #0000); pointer-events: none; }
  .bars { position: absolute; z-index: 2; top: var(--top); left: var(--side); right: var(--side); display: flex; gap: 6px; }
  .bars i { flex: 1; height: 3px; border-radius: 3px; background: #ffffff3a; overflow: hidden; position: relative; }
  .bars i::after { content: ''; position: absolute; inset: 0; background: #fff; transform-origin: left; transform: scaleX(var(--p)); }
  .brand { position: absolute; z-index: 2; top: calc(var(--top) + 18px); left: var(--side); }
  .close { position: absolute; z-index: 3; top: calc(var(--top) + 14px); right: var(--side); display: inline-flex; align-items: center; gap: 8px; padding: 8px 14px 8px 16px; border-radius: 999px; border: 1px solid #ffffff30; background: #000000a8; color: #fff; cursor: pointer; font: inherit; font-size: 14px; font-weight: 600; }
  .close kbd { font: inherit; font-size: 11px; color: #ffffffa0; border: 1px solid #ffffff40; border-radius: 6px; padding: 0 5px; }
  @media not (hover: hover) { .close kbd { display: none; } }
  .zones { position: absolute; inset: calc(var(--top) + 70px) 0 50px; display: grid; grid-template-columns: 30% 70%; }
  .zones button { border: 0; background: none; cursor: pointer; -webkit-tap-highlight-color: transparent; }
  .hint { position: absolute; bottom: max(14px, env(safe-area-inset-bottom)); left: 50%; transform: translateX(-50%); font-size: 12px; color: #ffffff90; padding: 5px 12px; border-radius: 999px; background: #0000008a; white-space: nowrap; pointer-events: none; }

  /* ---------- сцена ---------- */
  .scene { position: absolute; inset: 0; overflow: hidden; }
  .bd { position: absolute; inset: -4%; background: #111 center / cover; animation: inBd 1.1s cubic-bezier(0.2, 0.8, 0.2, 1) both, drift 9s linear 1.1s forwards; }
  .bd.none { background: radial-gradient(70% 70% at 70% 40%, #2a2a2e, #000); }
  @keyframes inBd { from { opacity: 0; transform: scale(1.12) translateX(8%); } to { opacity: 1; transform: scale(1.02); } }
  @keyframes drift { from { transform: scale(1.02); } to { transform: scale(1.12) translate3d(-2%, -1%, 0); } }
  .shade { position: absolute; inset: 0; background: linear-gradient(90deg, #000 0%, #000000e0 34%, #00000070 62%, #00000040 100%), linear-gradient(0deg, #000 0%, #0000 40%); }
  .big { position: absolute; right: 2cqw; bottom: -4cqw; font-size: 26cqw; font-weight: 900; line-height: 1; letter-spacing: -0.06em; color: transparent; -webkit-text-stroke: 1px #ffffff1c; opacity: 0; transform: translateX(8%); animation: bigIn 1.6s var(--ease) both 0.3s; }
  @keyframes bigIn { to { opacity: 1; transform: none; } }
  .txt { position: absolute; z-index: 3; left: var(--side); top: 50%; transform: translateY(-46%); width: 36cqw; display: grid; gap: 16px; }
  .kick { display: flex; align-items: center; gap: 10px; font-size: 12.5px; font-weight: 700; letter-spacing: 0.14em; text-transform: uppercase; color: #ffffffb8; animation: fadeUp 0.8s var(--ease) both 0.1s; }
  .kick .n { display: inline-grid; place-items: center; width: 26px; height: 26px; border-radius: 50%; border: 1px solid #ffffff55; font-size: 11px; letter-spacing: 0; }
  h2 { margin: 0; font-size: clamp(30px, 5cqw, 76px); line-height: 1; letter-spacing: -0.035em; font-weight: 800; }
  .ln { display: block; overflow: hidden; padding-bottom: 0.06em; }
  .ln > span { display: inline-block; transform: translateY(110%); animation: lnUp 0.9s var(--ease) both; animation-delay: calc(0.15s + var(--d, 0) * 0.12s); }
  @keyframes lnUp { to { transform: none; } }
  .txt p { margin: 0; font-size: clamp(14px, 1.35cqw, 19px); line-height: 1.5; color: #ffffffbd; max-width: 34ch; }
  .fade { opacity: 0; transform: translateY(14px); animation: fadeUp 0.8s var(--ease) both; animation-delay: calc(var(--d, 0) * 1s); }
  @keyframes fadeUp { to { opacity: 1; transform: none; } }
  .pop { opacity: 0; transform: scale(0.6); animation: pop 0.6s var(--spring) both; animation-delay: calc(var(--d, 0) * 1s); }
  @keyframes pop { to { opacity: 1; transform: none; } }
  .rise { opacity: 0; transform: translateY(40px) scale(0.96); animation: rise 0.8s var(--ease) both; animation-delay: calc(var(--d, 0) * 1s); }
  @keyframes rise { to { opacity: 1; transform: none; } }

  /* экран под углом */
  .tilt { position: absolute; z-index: 3; right: 6cqw; top: 15%; bottom: 11%; width: 47cqw; perspective: 1800px; }
  .ui { position: relative; width: 100%; height: 100%; background: #050506; border-radius: 18px; overflow: hidden; box-shadow: 0 0 0 1px #ffffff1f, 0 40px 120px #000; font-size: 13px; line-height: 1.4; transform-origin: 30% 50%; animation: tiltIn 1.1s cubic-bezier(0.2, 0.85, 0.25, 1) both 0.05s, float 7s ease-in-out infinite 1.2s; }
  @keyframes tiltIn { from { opacity: 0; transform: rotateY(-28deg) rotateX(8deg) translateX(34cqw) scale(0.94); } to { opacity: 1; transform: rotateY(-16deg) rotateX(5deg); } }
  @keyframes float { 0%, 100% { transform: rotateY(-16deg) rotateX(5deg); } 50% { transform: rotateY(-12deg) rotateX(3deg) translateY(-8px); } }

  /* уход сцены: слоями */
  .scene:global(.out) { z-index: 2; pointer-events: none; animation: outA 0.9s linear forwards; }
  @keyframes outA { 0%, 40% { opacity: 1; } 100% { opacity: 0; } }
  .scene:global(.out) .txt { animation: outTxt 0.7s cubic-bezier(0.6, 0, 0.4, 1) forwards; }
  @keyframes outTxt { to { opacity: 0; translate: -14cqw 0; } }
  .scene:global(.out) .tilt { animation: outTilt 0.85s cubic-bezier(0.6, 0, 0.4, 1) forwards; }
  @keyframes outTilt { to { opacity: 0; translate: -52cqw 0; scale: 0.86; } }
  .scene:global(.out) .bd { animation: outBd 0.9s cubic-bezier(0.6, 0, 0.4, 1) forwards; }
  @keyframes outBd { to { opacity: 0; transform: scale(1.06) translateX(-6%); } }

  /* ---------- мини-интерфейс Nova ---------- */
  .uitop { display: flex; align-items: center; gap: 16px; padding: 12px 16px; font-size: 12px; color: #ffffff9a; }
  .uitop img { width: 26px; }
  .uitop b { color: #fff; font-weight: 600; position: relative; }
  .uitop b::after { content: ''; position: absolute; left: 0; right: 0; bottom: -6px; height: 2px; background: #fff; border-radius: 2px; }
  .uitop .me { margin-left: auto; font-style: normal; }
  .cap { display: inline-flex; align-items: center; gap: 6px; padding: 7px 14px; border-radius: 999px; background: #ffffff1f; font-weight: 600; font-size: 12px; white-space: nowrap; transition: background 0.3s, color 0.3s, opacity 0.3s; }
  .cap.w { background: #fff; color: #000; }
  .cap.o { background: none; box-shadow: inset 0 0 0 1px #ffffff55; }
  .post { border-radius: 9px; background: #222 center / cover; aspect-ratio: 2 / 3; box-shadow: 0 10px 30px #0008; }
  .av { width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; font-weight: 700; font-size: 12px; font-style: normal; color: #000; background: #e9e9ec; box-shadow: 0 0 0 2px #050506; flex: none; }
  .av.b { background: #bdbdc4; }
  .av.c { background: #8e8e96; color: #fff; }
  .av.d { background: #fff; }
  .ui :global(.pressed) { animation: press 0.35s var(--ease) both; }
  @keyframes press { 50% { transform: scale(0.92); } }

  .cur { position: absolute; left: 0; top: 0; z-index: 9; width: 22px; height: 22px; margin: -3px 0 0 -4px; opacity: 0; pointer-events: none; }
  .cur svg { width: 22px; height: 22px; filter: drop-shadow(0 2px 4px #000); }
  .cur::after { content: ''; position: absolute; left: -12px; top: -12px; width: 44px; height: 44px; border-radius: 50%; border: 2px solid #fff; opacity: 0; }
  .cur:global(.tap)::after { animation: ring 0.55s ease-out both; }
  @keyframes ring { 0% { opacity: 1; transform: scale(0.3); } 100% { opacity: 0; transform: scale(1.3); } }

  /* главная */
  .u-home .hero { position: relative; margin: 4px 16px 0; height: 52%; border-radius: 14px; background: #1a1a1d center / cover; overflow: hidden; }
  .u-home .hero::before { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, #000d, #0000 70%); }
  .u-home .hero .t { position: absolute; left: 18px; bottom: 16px; display: grid; gap: 8px; }
  .u-home .hero .t { right: 18px; }
  .u-home .hero .t strong { font-size: 24px; letter-spacing: -0.02em; line-height: 1.1; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .u-home .hero .row { display: flex; gap: 8px; }
  .u-home h4 { margin: 14px 16px 8px; font-size: 13px; }
  .u-home .rowp { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 10px; padding: 0 16px; }
  .u-home .cw { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; padding: 0 16px; }
  .u-home .cw div { position: relative; aspect-ratio: 16 / 9; border-radius: 9px; background: #1a1a1d center / cover; overflow: hidden; }
  .u-home .cw div::after { content: ''; position: absolute; left: 0; bottom: 0; height: 3px; width: 100%; background: #fff; transform-origin: left; transform: scaleX(var(--p)); }

  /* подбор */
  .u-pick { display: grid; grid-template-rows: auto auto auto auto minmax(0, 1fr); justify-items: center; padding: 0 20px 18px; gap: 12px; }
  .u-pick .uitop { justify-self: stretch; margin: 0 -20px; }
  .u-pick h3 { margin: 4px 0 0; font-size: clamp(16px, 2cqw, 26px); letter-spacing: -0.02em; }
  .u-pick .field { width: min(520px, 92%); display: flex; align-items: center; gap: 10px; padding: 12px 16px; border-radius: 999px; background: #1a1a1d; box-shadow: inset 0 0 0 1px #ffffff26; font-size: 14px; min-height: 46px; }
  .u-pick .lens { width: 12px; height: 12px; border-radius: 50%; border: 2px solid #ffffffa0; flex: none; }
  .u-pick .caret { width: 2px; height: 18px; background: #fff; animation: blink 1s steps(2) infinite; }
  @keyframes blink { 50% { opacity: 0; } }
  .u-pick .chips { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
  .u-pick .chips .cap { opacity: 0.5; }
  .u-pick .chips .cap.lit { opacity: 1; background: #fff; color: #000; }
  .u-pick .fan { position: relative; width: 100%; height: 100%; min-height: 0; margin-top: 4px; }
  .u-pick .fan .post { position: absolute; left: 50%; bottom: 0; height: 100%; width: auto; max-width: 30%; transform-origin: 50% 120%; opacity: 0; transform: translateX(-50%) translateY(40px); animation: fanOut 0.9s var(--spring) both; animation-delay: calc(2.8s + var(--k) * 0.12s); }
  @keyframes fanOut { to { opacity: 1; transform: translateX(calc(-50% + var(--x))) rotate(var(--r)); } }
  .u-pick .fan .m { position: absolute; top: 6px; right: 6px; font-size: 10px; font-weight: 800; background: #fff; color: #000; border-radius: 999px; padding: 1px 6px; }

  /* вместе */
  .u-together { display: grid; }
  .u-together .bdp { position: absolute; inset: 0; background: center / cover; opacity: 0.35; }
  .u-together .bdp::after { content: ''; position: absolute; inset: 0; background: linear-gradient(0deg, #050506 10%, #0000); }
  .u-together .card { position: relative; margin: auto; width: min(430px, 86%); padding: 22px; border-radius: 20px; background: #121215; box-shadow: 0 0 0 1px #ffffff1f, 0 30px 80px #000; display: grid; gap: 14px; }
  .u-together h5 { margin: 0; font-size: 20px; letter-spacing: -0.02em; line-height: 1.1; }
  .u-together .hd { display: flex; gap: 14px; align-items: center; }
  .u-together .hd .post { width: 54px; border-radius: 8px; flex: none; }
  .u-together .hd small, .u-together .lab { display: block; font-size: 11px; color: #a1a1aa; text-transform: uppercase; letter-spacing: 0.1em; font-weight: 700; }
  .u-together .live { display: inline-flex; align-items: center; gap: 6px; margin-top: 4px; font-size: 12px; color: #ffffffc0; }
  .u-together .live i { width: 7px; height: 7px; border-radius: 50%; background: #fff; animation: blink 1.4s ease-in-out infinite; }
  .u-together .who { display: grid; gap: 8px; }
  .u-together .who > div { display: flex; align-items: center; gap: 10px; font-size: 13px; }
  .u-together .nm { display: grid; line-height: 1.25; }
  .u-together .nm small { color: #a1a1aa; font-size: 11.5px; }
  .u-together .nm small.sw { color: #fff; }
  .u-together .who .cap { margin-left: auto; }
  .u-together .who .cap.sw { background: #ffffff1f; color: #fff; box-shadow: none; }
  .u-together .inv { display: flex; align-items: center; gap: 10px; padding-top: 12px; border-top: 1px solid #ffffff14; font-size: 12px; color: #a1a1aa; }
  .u-together .inv .cap { margin-left: auto; padding: 5px 11px; font-size: 11px; }

  /* комната */
  .u-room { display: grid; grid-template-columns: minmax(0, 1fr) 34%; }
  .u-room .vid { position: relative; background: #1a1a1d center / cover; }
  .u-room .vid::after { content: ''; position: absolute; inset: 0; background: linear-gradient(0deg, #000c, #0000 40%); }
  .u-room .seek { position: absolute; left: 14px; right: 14px; bottom: 14px; z-index: 2; height: 4px; border-radius: 4px; background: #ffffff40; }
  .u-room .seek i { position: absolute; inset: 0; background: #fff; border-radius: 4px; transform-origin: left; transform: scaleX(0.42); animation: seek 6.5s linear both; }
  @keyframes seek { to { transform: scaleX(0.47); } }
  .u-room .mk { position: absolute; top: -26px; width: 22px; margin-left: -11px; font-size: 16px; text-align: center; }
  .u-room .viewers { position: absolute; left: 14px; bottom: 30px; z-index: 2; display: flex; gap: 6px; align-items: center; }
  .u-room .viewers .av { width: 34px; height: 34px; }
  .u-room .talk { position: relative; }
  .u-room .talk::before { content: ''; position: absolute; inset: -5px; border-radius: 50%; border: 2px solid #fff; opacity: 0; animation: speak 1.2s ease-out infinite 1s; }
  @keyframes speak { 0% { opacity: 0.9; transform: scale(0.9); } 100% { opacity: 0; transform: scale(1.35); } }
  .u-room .wave { display: flex; gap: 2px; align-items: center; height: 18px; margin-left: 6px; }
  .u-room .wave i { width: 3px; height: 100%; background: #fff; border-radius: 2px; transform: scaleY(0.2); animation: wave 0.9s ease-in-out infinite; animation-delay: calc(var(--k) * -0.17s); }
  @keyframes wave { 50% { transform: scaleY(1); } }
  .u-room .emo { position: absolute; bottom: 40px; right: 14px; z-index: 3; font-size: 24px; opacity: 0; animation: emo 2.4s var(--ease) both; animation-delay: calc(1.6s + var(--k) * 0.55s); }
  @keyframes emo { 0% { opacity: 0; transform: scale(0.5); } 15% { opacity: 1; transform: translateY(-20px) scale(1.15); } 100% { opacity: 0; transform: translate(var(--x), -200px); } }
  .u-room .side { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; background: #0c0c0e; border-left: 1px solid #ffffff14; min-width: 0; }
  .u-room h6 { margin: 0; padding: 12px 14px; font-size: 12px; color: #a1a1aa; font-weight: 600; }
  .u-room .chat { display: grid; align-content: end; gap: 8px; padding: 0 12px 10px; }
  .u-room .msg { display: flex; gap: 8px; align-items: flex-end; }
  .u-room .msg .av { width: 24px; height: 24px; font-size: 10px; }
  .u-room .msg p { margin: 0; padding: 7px 10px; border-radius: 12px 12px 12px 4px; background: #1d1d21; font-size: 12px; line-height: 1.35; }
  .u-room .tm { display: inline-block; padding: 0 6px; border-radius: 6px; background: #fff; color: #000; font-weight: 700; font-size: 11px; margin-right: 4px; }
  .u-room .q { margin: 0 12px 12px; padding: 8px; border-radius: 12px; background: #17171a; display: flex; align-items: center; gap: 8px; font-size: 11.5px; min-width: 0; }
  .u-room .q > div:nth-child(2) { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .u-room .q .post { width: 28px; border-radius: 5px; flex: none; }
  .u-room .q span { color: #a1a1aa; display: block; font-size: 10.5px; }
  .u-room .q .cap { margin-left: auto; padding: 4px 9px; font-size: 11px; color: #fff; }

  /* оценки */
  .u-rate { display: grid; grid-template-columns: 36% minmax(0, 1fr); gap: 22px; padding: 24px; align-items: center; }
  .u-rate .post { width: 100%; }
  .u-rate .info { min-width: 0; }
  .u-rate h5 { margin: 0 0 4px; font-size: 22px; letter-spacing: -0.02em; line-height: 1.15; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .u-rate .meta { color: #a1a1aa; font-size: 12px; margin-bottom: 14px; min-height: 1em; }
  .u-rate .stars { display: flex; gap: 6px; margin-bottom: 8px; }
  .u-rate .stars :global(svg) { width: 30px; height: 30px; display: block; }
  .u-rate .stars :global(.f) { transform: scale(0); transform-origin: center; transform-box: fill-box; animation: starIn 0.5s var(--spring) both; animation-delay: calc(1.4s + var(--k) * 0.22s); }
  @keyframes starIn { to { transform: none; } }
  .u-rate .mine { font-size: 12px; color: #a1a1aa; margin-bottom: 16px; }
  .u-rate .mine b { color: #fff; font-size: 15px; }
  .u-rate .rv { display: grid; gap: 8px; }
  .u-rate .rv > div { display: flex; gap: 10px; align-items: flex-start; padding: 10px 12px; border-radius: 12px; background: #141417; font-size: 12px; line-height: 1.4; }
  .u-rate .rv b { display: block; font-size: 12px; }
  .u-rate .sc { margin-left: auto; font-weight: 800; white-space: nowrap; }

  /* профиль */
  .u-prof .cover { height: 34%; background: #1a1a1d center / cover; position: relative; }
  .u-prof .cover::after { content: ''; position: absolute; inset: 0; background: linear-gradient(0deg, #050506, #0005); }
  .u-prof .head { position: relative; margin: -46px 22px 0; display: flex; align-items: flex-end; gap: 14px; }
  .u-prof .head .av { width: 78px; height: 78px; font-size: 28px; box-shadow: 0 0 0 4px #050506; }
  .u-prof .head strong { font-size: 22px; letter-spacing: -0.02em; display: block; }
  .u-prof .head small { color: #a1a1aa; }
  .u-prof .nums { display: flex; margin: 18px 22px 0; }
  .u-prof .nums div { padding: 0 18px; border-left: 1px solid #ffffff22; }
  .u-prof .nums div:first-child { padding-left: 0; border: 0; }
  .u-prof .nums b { display: block; font-size: 26px; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
  .u-prof .nums span { color: #a1a1aa; font-size: 11.5px; }
  .u-prof .chart { display: flex; align-items: flex-end; gap: 6px; height: 22%; margin: 18px 22px 0; }
  .u-prof .chart i { flex: 1; height: var(--h); background: #fff; border-radius: 4px 4px 1px 1px; transform-origin: bottom; transform: scaleY(0); opacity: 0.85; animation: grow 0.8s var(--ease) both; animation-delay: calc(1.6s + var(--k) * 0.06s); }
  @keyframes grow { to { transform: none; } }
  .u-prof .badges { position: absolute; right: 22px; top: 38%; display: flex; gap: 8px; }
  .u-prof .badges span { width: 44px; height: 44px; border-radius: 50%; display: grid; place-items: center; background: #1b1b1f; box-shadow: inset 0 0 0 1px #ffffff2a; font-size: 20px; }

  /* ---------- финал: стена постеров ---------- */
  .fin { display: grid; place-items: center; text-align: center; }
  .swarm { position: absolute; inset: 0; animation: wallDrift 14s linear both 1.8s; }
  @keyframes wallDrift { to { transform: scale(1.08) rotate(-1.5deg); } }
  .swarm .post { position: absolute; left: 50%; top: 50%; width: var(--pw); border-radius: 10px; opacity: 0; transform: translate(-50%, -50%) translate(var(--fx), var(--fy)) rotate(var(--fr)) scale(1.3); animation: swarm 1.5s cubic-bezier(0.2, 0.9, 0.25, 1) both; animation-delay: var(--dl); }
  @keyframes swarm { 0% { opacity: 0; } 25% { opacity: 1; } 100% { opacity: 0.62; transform: translate(-50%, -50%) translate(var(--gx), var(--gy)); } }
  .vig { position: absolute; inset: 0; z-index: 1; background: radial-gradient(42% 46% at 50% 50%, #000000f0 0%, #000000c0 45%, #00000040 100%); opacity: 0; animation: fadeUp 1s both 1.2s; }
  .mid { position: relative; z-index: 2; display: grid; justify-items: center; gap: 16px; padding: 0 24px; }
  .mark img { display: block; width: min(150px, 30vw); height: auto; opacity: 0; transform: scale(0.7); animation: pop 1s var(--spring) both 1.9s; }
  .fin h2 { font-size: clamp(34px, 6.4cqw, 84px); }
  .mid p { margin: 0; color: #ffffffb0; }
  .go { border: 0; cursor: pointer; padding: 14px 28px; border-radius: 999px; background: #fff; color: #000; font: inherit; font-weight: 700; font-size: 16px; }
  .go:focus-visible, .close:focus-visible { outline: 2px solid #fff; outline-offset: 3px; }

  /* ---------- телефон и узкое окно ---------- */
  @container tour (max-width: 640px) {
    .txt { left: 7cqw; right: 7cqw; width: auto; top: calc(var(--top) + 76px); transform: none; gap: 10px; }
    h2 { font-size: 10cqw; }
    .txt p { font-size: 14px; }
    .big { font-size: 60cqw; bottom: auto; top: 22%; }
    .tilt { left: 6cqw; right: 6cqw; width: auto; top: auto; bottom: max(48px, calc(env(safe-area-inset-bottom) + 36px)); height: 44%; perspective: 1400px; }
    .ui { font-size: 11px; animation: tiltInS 1.1s var(--ease) both 0.05s; transform: rotateX(8deg); }
    .u-home .rowp { grid-template-columns: repeat(5, minmax(0, 1fr)); }
    .u-home .rowp > :nth-child(n + 6) { display: none; }
    .u-room { grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) auto; }
    .u-room .side { border-left: 0; border-top: 1px solid #ffffff14; }
    .u-room .chat .msg:first-child, .u-room h6 { display: none; }
    .u-rate { padding: 16px; gap: 14px; }
    .u-rate h5 { font-size: 16px; }
    .u-home .hero .t strong { font-size: 17px; }
    .u-prof .nums div { padding: 0 10px; }
    .u-prof .nums b { font-size: 20px; }
    .u-prof .badges { display: none; }
    .fin h2 { font-size: 9.5cqw; }
  }
  @keyframes tiltInS { from { opacity: 0; transform: rotateX(24deg) translateY(60px) scale(0.92); } to { opacity: 1; transform: rotateX(8deg); } }
  @media (max-height: 560px) and (max-width: 1000px) {
    .tilt { top: 18%; bottom: 8%; }
    .txt p { display: none; }
  }

  /* анимации выключены в профиле: сразу конечный вид */
  .still :global(*), .still :global(*::before), .still :global(*::after) { animation-duration: 0s !important; animation-delay: 0s !important; animation-iteration-count: 1 !important; transition: none !important; }
</style>
