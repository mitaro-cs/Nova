<script lang="ts">
  import { fade } from 'svelte/transition';
  import { api } from '$lib/api';
  import { catalog, loadCatalog } from '$lib/catalog.svelte';
  import { motionOn } from '$lib/motion';
  import type { Card, ExtCard } from '$lib/types';
  import Logo from './Logo.svelte';

  // Экскурсия «Трейлер» (выбор владельца 28.11, макет CGFfhMqEW91x2i61sNkWbD): короткий ролик о Nova из семи сцен по 5,2 с,
  // как сторис. Никуда не переходит и ничего не открывает - сцены собраны из постеров и кадров этой библиотеки (и подборок
  // IMDb, если своих мало). Полоски сверху - ход; нажатие справа - дальше, слева - назад, удержание - пауза; стрелки, Esc.
  // Запуск: после знакомства и событием `nova-tour` (профиль → «Экскурсия»).
  type Art = { poster: string | null; backdrop: string | null; title: string; match: number | null; genres: string[] };
  const SCENES = 7;
  const DUR = 5200;
  let open = $state(false);
  let cur = $state(0);
  let progress = $state(0);
  let paused = $state(false);
  let typed = $state('');
  let stars = $state(0);
  let match = $state(0);
  let dealt = $state(false);
  let pool = $state<ExtCard[]>([]);
  const timers: ReturnType<typeof setTimeout>[] = [];
  const later = (fn: () => void, ms: number) => timers.push(setTimeout(fn, ms));
  const quiet = () => timers.splice(0).forEach(clearTimeout);
  const moving = $derived(motionOn());

  const own = $derived<Art[]>((catalog.items ?? []).map((c: Card) => ({ poster: c.posterLarge ?? c.poster, backdrop: c.backdrop ?? c.backdropSmall, title: c.title, match: c.matchPct, genres: c.genres })));
  const ext = $derived<Art[]>(pool.map((e) => ({ poster: e.poster, backdrop: null, title: e.title, match: null, genres: e.genres })));
  const shots = $derived(own.filter((a) => a.backdrop));
  const posters = $derived([...own, ...ext].filter((a, i, all) => a.poster && all.findIndex((b) => b.poster === a.poster) === i));
  const shot = (i: number) => shots.length ? shots[i % shots.length].backdrop : null;
  const poster = (i: number) => posters.length ? posters[i % posters.length].poster : null;
  const comedy = $derived.by(() => {
    const funny = posters.filter((a) => a.genres.some((g) => /комед|comedy/i.test(g)));
    return [...funny, ...posters.filter((a) => !funny.includes(a))].slice(0, 5);
  });
  const rated = $derived(posters.find((a) => a.match != null && a.match >= 70) ?? posters[3] ?? posters[0] ?? null);
  const wall = $derived(posters.slice(0, 24));
  const next = $derived(posters[5] ?? posters[0] ?? null);

  $effect(() => {
    const start = () => {
      void loadCatalog();
      if (!pool.length) api<{ rows: { items: ExtCard[] }[] }>('/api/discover').then((r) => (pool = r.rows.flatMap((row) => row.items).slice(0, 40)), () => {});
      open = true;
      show(0);
    };
    window.addEventListener('nova-tour', start);
    return () => window.removeEventListener('nova-tour', start);
  });

  // Пока открыта - страница под ней не прокручивается.
  $effect(() => {
    if (!open) return;
    document.documentElement.classList.add('ob-lock');
    return () => document.documentElement.classList.remove('ob-lock');
  });

  let startedAt = 0;
  let pausedAt = 0;
  function show(i: number) {
    quiet();
    cur = Math.max(0, Math.min(SCENES - 1, i));
    startedAt = performance.now();
    progress = 0;
    typed = '';
    dealt = false;
    stars = 0;
    match = 0;
    if (cur === 1) {
      const text = 'что-нибудь смешное на вечер';
      const step = moving ? 50 : 0;
      for (let k = 1; k <= text.length; k++) later(() => (typed = text.slice(0, k)), 450 + k * step);
      later(() => (dealt = true), 450 + text.length * step + 150);
    }
    if (cur === 4) {
      [1, 2, 3, 4, 4.5].forEach((v, k) => later(() => (stars = v), 600 + k * 240));
      const goal = rated?.match && rated.match >= 70 ? rated.match : 92;
      later(() => countTo(goal), 1900);
    }
  }
  function countTo(goal: number) {
    const t0 = performance.now();
    const tick = (t: number) => {
      const p = Math.min(1, (t - t0) / 900);
      match = Math.round(goal * (1 - (1 - p) ** 3));
      if (p < 1 && open && cur === 4) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }
  // Ход сцены - по кадрам, пауза сдвигает начало.
  $effect(() => {
    if (!open) return;
    let raf = 0;
    const loop = (t: number) => {
      if (!paused && !document.hidden) {
        const p = (t - startedAt) / DUR;
        if (cur < SCENES - 1) {
          progress = Math.min(1, p);
          if (p >= 1) show(cur + 1);
        } else progress = 1;
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  });
  function close() {
    quiet();
    open = false;
    paused = false;
  }
  function hold(on: boolean) {
    if (on && !paused) {
      paused = true;
      pausedAt = performance.now();
    } else if (!on && paused) {
      paused = false;
      startedAt += performance.now() - pausedAt;
    }
  }
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let held = false;
  function down() {
    held = false;
    clearTimeout(holdTimer);
    holdTimer = setTimeout(() => {
      held = true;
      hold(true);
    }, 220);
  }
  function up(go: number) {
    clearTimeout(holdTimer);
    if (held) hold(false);
    else if (go < 0) show(cur - 1);
    else if (cur < SCENES - 1) show(cur + 1);
    held = false;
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
  $effect(() => () => quiet());

  const fill = (k: number) => (stars >= k ? 'full' : stars >= k - 0.5 ? 'half' : '');
</script>

<svelte:window onkeydown={key} />

{#if open}
  <div class="tr" class:still={!moving} role="dialog" aria-modal="true" aria-label="Экскурсия по Nova" transition:fade={{ duration: moving ? 400 : 0 }}>
    <div class="bars" aria-hidden="true">
      {#each { length: SCENES } as _, i (i)}<i style:--p={i < cur ? 1 : i === cur ? progress : 0}></i>{/each}
    </div>
    <div class="brand"><Logo /></div>
    <button class="close" onclick={close}>Закрыть</button>

    {#key cur}
      <div class="scene" data-scene={cur} in:fade={{ duration: moving ? 450 : 0 }} out:fade={{ duration: moving ? 300 : 0 }}>
        {#if cur === 0}
          {#if shot(0)}<div class="kb" style:background-image="url({shot(0)})"></div>{:else if wall.length}<div class="pw">{#each wall as a, i (i)}<img src={a.poster} alt="" />{/each}</div>{/if}
          <div class="shade"></div>
          <div class="cap"><small>Главная</small><h2>Каждый вечер - новое кино</h2><p>Свежее на Nova, то, что вы отметили, и популярное в мире. Кадры сменяются сами.</p></div>
        {:else if cur === 1}
          {#if shot(1)}<div class="kb dim" style:background-image="url({shot(1)})"></div>{/if}
          <div class="shade"></div>
          <div class="vis ask">
            <div class="field"><span>{typed}</span><i class="caret"></i></div>
            <div class="fan" class:dealt>
              {#each comedy as a, i (i)}<img src={a.poster} alt="" style:--x={i - (comedy.length - 1) / 2} style:--d="{i * 90}ms" />{/each}
            </div>
          </div>
          <div class="cap"><small>Подбор</small><h2>Скажите словами, что хочется</h2><p>«Комедия на вечер», «короткое про космос» - Nova поймёт и подберёт.</p></div>
        {:else if cur === 2}
          {#if shot(2)}<div class="kb dim" style:background-image="url({shot(2)})"></div>{/if}
          <div class="shade"></div>
          <div class="vis">
            <div class="screen" style:background-image={shot(2) ? `url(${shot(2)})` : undefined}><span class="pb"><i></i></span></div>
            <div class="people">
              <span class="who" style:--i={0}><i style:background="#e9e4da">В</i>Вы</span>
              <span class="who" style:--i={1}><i style:background="#d6e4f0">А</i>Аня</span>
              <span class="who" style:--i={2}><i style:background="#f0dcd6">М</i>Миша</span>
            </div>
            <p class="synced">У всех одна секунда: <b>1:12:40</b></p>
          </div>
          <div class="cap"><small>Смотреть вместе</small><h2>Одно кино - на всех экранах</h2><p>Создайте комнату и позовите друзей ссылкой. Пауза и перемотка - у всех сразу, где бы кто ни был.</p></div>
        {:else if cur === 3}
          {#if shot(3)}<div class="kb dim" style:background-image="url({shot(3)})"></div>{/if}
          <div class="shade"></div>
          <div class="vis room">
            <div class="screen" style:background-image={shot(3) ? `url(${shot(3)})` : undefined}><span class="pb"><i></i></span></div>
            <div class="chat">
              <div class="msg" style:--i={0}><i style:background="#d6e4f0">А</i><span>смотри, что сейчас будет</span></div>
              <div class="msg" style:--i={1}><i style:background="#f0dcd6">М</i><span>перемотай на <time>0:48:12</time></span></div>
              <div class="msg third" style:--i={2}><i style:background="#e9e4da">В</i><span>ахаха, классика</span></div>
            </div>
            <div class="voice"><span class="wave"><i></i><i></i><i></i><i></i></span>Аня говорит</div>
            {#if next}<div class="queue">{#if next.poster}<img src={next.poster} alt="" />{/if}<div><b>Дальше: «{next.title}»</b><span>предложил Миша</span></div><em>👍 3</em></div>{/if}
            <span class="float" style:--i={0}>😂</span><span class="float" style:--i={1}>🔥</span><span class="float" style:--i={2}>❤️</span>
          </div>
          <div class="cap"><small>В комнате</small><h2>Чат, голос и реакции</h2><p>Время в сообщении открывает тот самый момент. Голос, реакции, а что смотреть дальше - решает голосование.</p></div>
        {:else if cur === 4}
          {#if shot(4)}<div class="kb dim" style:background-image="url({shot(4)})"></div>{/if}
          <div class="shade"></div>
          <div class="vis rate">
            {#if rated?.poster}<img src={rated.poster} alt="" />{/if}
            <div class="stars" aria-hidden="true">{#each [1, 2, 3, 4, 5] as k (k)}<s class={fill(k)}></s>{/each}</div>
            <span class="match" class:on={match > 0}>Совпадение {match}%</span>
          </div>
          <div class="cap"><small>Оценки</small><h2>Чем больше оценок - тем точнее</h2><p>Звёзды с половинками. Nova учится на них и показывает, насколько фильм вам подходит.</p></div>
        {:else if cur === 5}
          <div class="pw drift">{#each wall as a, i (i)}<img src={a.poster} alt="" />{/each}</div>
          <div class="shade"></div>
          <div class="cap"><small>Профиль</small><h2>Ваше кино - в одном месте</h2><p>Любимые фильмы, отзывы, статистика и подборки с друзьями. Отсюда же - чаты и эта экскурсия.</p>
            <div class="chips">{#each ['Любимое', 'Оценки', 'Статистика', 'Подборки'] as c, i (c)}<span style:--i={i}>{c}</span>{/each}</div></div>
        {:else}
          <div class="pw end">{#each wall.slice(0, 18) as a, i (i)}<img src={a.poster} alt="" />{/each}</div>
          <div class="endshade"></div>
          <div class="final">
            <span class="mark"><Logo /></span>
            <h2>Приятного просмотра</h2>
            <p>Экскурсию можно повторить в профиле.</p>
            <button class="go" onclick={close}>Начать смотреть</button>
          </div>
        {/if}
      </div>
    {/key}

    {#if cur < SCENES - 1}
      <div class="zones">
        <button aria-label="Назад" onpointerdown={down} onpointerup={() => up(-1)} onpointerleave={() => { clearTimeout(holdTimer); if (held) hold(false); }}></button>
        <button aria-label="Дальше" onpointerdown={down} onpointerup={() => up(1)} onpointerleave={() => { clearTimeout(holdTimer); if (held) hold(false); }}></button>
      </div>
      <span class="hint">{paused ? 'Пауза' : 'Удерживайте, чтобы остановить'}</span>
    {/if}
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
    --top: max(18px, env(safe-area-inset-top));
    --side: max(24px, 5vw);
  }
  .bars { position: absolute; z-index: 6; top: var(--top); left: var(--side); right: var(--side); display: flex; gap: 5px; }
  .bars i { flex: 1; height: 3px; border-radius: 2px; background: #ffffff33; overflow: hidden; }
  .bars i::after { content: ''; display: block; height: 100%; background: #fff; transform: scaleX(var(--p)); transform-origin: left; }
  .brand { position: absolute; z-index: 6; top: calc(var(--top) + 16px); left: var(--side); height: 26px; opacity: 0.9; }
  .brand :global(svg), .brand :global(img) { height: 26px; width: auto; }
  .close { position: absolute; z-index: 7; top: calc(var(--top) + 12px); right: var(--side); padding: 6px 0; border: 0; background: none; color: #fff; font: inherit; font-weight: 600; opacity: 0.85; cursor: pointer; }
  .close:hover { opacity: 1; }
  .hint { position: absolute; z-index: 6; left: 50%; bottom: max(16px, env(safe-area-inset-bottom)); transform: translateX(-50%); color: #ffffff80; font-size: 12px; white-space: nowrap; }
  .zones { position: absolute; inset: 0; z-index: 4; display: grid; grid-template-columns: 1fr 2fr; }
  .zones button { border: 0; background: none; cursor: pointer; -webkit-tap-highlight-color: transparent; }

  /* Сцена: подпись внизу слева, картинка справа; на узком экране картинка сверху, подпись снизу. */
  .scene {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr);
    grid-template-areas: 'cap vis';
    align-items: center;
    gap: 40px;
    padding: calc(var(--top) + 84px) var(--side) max(64px, calc(env(safe-area-inset-bottom) + 48px));
  }
  .kb, .pw, .shade, .endshade { grid-area: auto; }
  .kb { position: absolute; inset: -4%; background: center / cover no-repeat; animation: kb 7s linear both; }
  .kb.dim { opacity: 0.32; }
  .shade { position: absolute; inset: 0; background: linear-gradient(90deg, #000e 0%, #0008 45%, #0000 75%), linear-gradient(#0000 55%, #000 100%); }
  .cap { grid-area: cap; position: relative; z-index: 3; align-self: end; max-width: 560px; }
  .cap small { display: block; margin-bottom: 10px; font-size: 12px; font-weight: 700; letter-spacing: 0.14em; text-transform: uppercase; color: #ffffffb0; }
  .cap h2 { margin: 0; font-size: clamp(34px, 4.4vw, 60px); line-height: 1.02; letter-spacing: -0.03em; text-wrap: balance; }
  .cap p { margin: 12px 0 0; max-width: 44ch; color: #d4d4d8; font-size: clamp(15px, 1.3vw, 18px); line-height: 1.45; }
  .cap > * { animation: up 0.8s var(--ease) both; }
  .cap > :nth-child(2) { animation-delay: 0.12s; }
  .cap > :nth-child(3) { animation-delay: 0.24s; }
  .cap > :nth-child(4) { animation-delay: 0.36s; }
  .vis { grid-area: vis; position: relative; z-index: 3; justify-self: center; width: min(100%, 640px); }

  /* Подбор */
  .field { display: flex; align-items: center; gap: 10px; height: 58px; padding: 0 22px; border: 1px solid #ffffff2e; border-radius: 999px; background: #ffffff14; font-size: 18px; }
  .caret { width: 2px; height: 22px; background: #fff; animation: blink 1s steps(1) infinite; }
  .fan { position: relative; height: clamp(220px, 32vh, 320px); margin-top: 28px; }
  .fan img { position: absolute; left: 50%; top: 10px; width: clamp(110px, 12vw, 160px); aspect-ratio: 2 / 3; object-fit: cover; border-radius: 14px; box-shadow: 0 24px 50px -16px #000; translate: -50% 0; opacity: 0; transform: translateY(60px) scale(0.8); transition: transform 0.7s cubic-bezier(0.2, 0.9, 0.3, 1.15) var(--d), opacity 0.4s var(--d); }
  .fan.dealt img { opacity: 1; transform: translateX(calc(var(--x) * min(80px, 17vw))) translateY(calc(max(var(--x), -1 * var(--x)) * 12px)) rotate(calc(var(--x) * 9deg)); }

  /* Вместе */
  .screen { position: relative; aspect-ratio: 16 / 9; border-radius: 18px; background: #18181b center / cover; box-shadow: 0 30px 80px -20px #000; overflow: hidden; }
  .pb { position: absolute; left: 16px; right: 16px; bottom: 14px; height: 4px; border-radius: 2px; background: #ffffff40; }
  .pb i { position: absolute; inset: 0; border-radius: 2px; background: #fff; transform-origin: left; animation: play 7s linear both; }
  .people { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 14px; }
  .who, .msg { animation: up 0.5s calc(var(--i) * 0.8s + 0.3s) var(--ease) both; }
  .who { display: flex; align-items: center; gap: 8px; padding: 6px 14px 6px 6px; border-radius: 999px; background: #ffffff14; font-weight: 600; font-size: 14px; white-space: nowrap; }
  .who i, .msg i { display: grid; place-items: center; flex: none; width: 26px; height: 26px; border-radius: 50%; color: #111; font-size: 12px; font-style: normal; font-weight: 800; }
  .synced { margin: 10px 0 0; color: #d4d4d8; font-size: 14px; font-variant-numeric: tabular-nums; animation: up 0.5s 2.2s var(--ease) both; }
  .room { display: grid; grid-template-columns: minmax(0, 1fr) 250px; gap: 12px; width: min(100%, 720px); }
  .room .screen { grid-row: span 2; }
  .chat, .voice, .queue { border: 1px solid #ffffff1a; border-radius: 16px; background: #141416e6; }
  .chat { display: grid; align-content: start; gap: 8px; padding: 12px; }
  .msg { display: flex; align-items: flex-start; gap: 8px; font-size: 13px; line-height: 1.35; }
  .msg i { width: 22px; height: 22px; font-size: 11px; }
  .msg span { padding: 6px 10px; border-radius: 12px; background: #ffffff14; }
  .msg time { font-weight: 700; text-decoration: underline; text-underline-offset: 2px; }
  .voice { display: flex; align-items: center; gap: 10px; padding: 10px 12px; font-size: 13px; font-weight: 600; }
  .wave { display: flex; align-items: center; gap: 3px; height: 18px; }
  .wave i { width: 3px; height: 100%; border-radius: 2px; background: #fff; animation: wave 0.9s ease-in-out infinite; }
  .wave i:nth-child(2) { animation-delay: 0.15s; }
  .wave i:nth-child(3) { animation-delay: 0.3s; }
  .wave i:nth-child(4) { animation-delay: 0.45s; }
  .queue { grid-column: 1 / -1; display: flex; align-items: center; gap: 10px; min-width: 0; padding: 10px 12px; font-size: 13px; animation: up 0.5s 3s var(--ease) both; }
  .queue img { width: 34px; aspect-ratio: 2 / 3; border-radius: 6px; object-fit: cover; }
  .queue div { min-width: 0; }
  .queue b { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .queue span { color: #a1a1aa; }
  .queue em { margin-left: auto; padding: 6px 10px; border-radius: 999px; background: #fff; color: #000; font-style: normal; font-weight: 800; white-space: nowrap; }
  .float { position: absolute; z-index: 4; left: calc(8% + var(--i) * 9%); top: 30%; font-size: 30px; pointer-events: none; animation: float 2.6s calc(var(--i) * 0.8s + 1s) ease-out both; }

  /* Оценки */
  .rate { display: grid; justify-items: center; gap: 18px; }
  .rate img { width: clamp(150px, 16vw, 220px); aspect-ratio: 2 / 3; object-fit: cover; border-radius: 16px; box-shadow: 0 30px 70px -20px #000; animation: up 0.7s var(--ease) both; }
  .stars { display: flex; gap: 6px; }
  .stars s { position: relative; width: 34px; height: 34px; text-decoration: none; }
  .stars s::before, .stars s::after { content: '★'; position: absolute; inset: 0; font-size: 34px; line-height: 1; }
  .stars s::before { color: #ffffff30; }
  .stars s::after { color: #fff; clip-path: inset(0 100% 0 0); transition: clip-path 0.25s; }
  .stars s.full::after { clip-path: inset(0); }
  .stars s.half::after { clip-path: inset(0 50% 0 0); }
  .match { padding: 8px 16px; border-radius: 999px; background: #fff; color: #000; font-weight: 800; font-variant-numeric: tabular-nums; opacity: 0; transform: scale(0.8); transition: opacity 0.3s, transform 0.4s cubic-bezier(0.2, 0.9, 0.3, 1.4); }
  .match.on { opacity: 1; transform: none; }

  /* Профиль и финал: стена постеров */
  .pw { position: absolute; inset: -12% -6%; display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 16px; align-content: start; opacity: 0.5; transform: rotate(-8deg); }
  .pw img { width: 100%; aspect-ratio: 2 / 3; object-fit: cover; border-radius: 14px; background: #151517; }
  .pw.drift { animation: drift 9s linear both; }
  .pw.end { opacity: 0.22; animation: drift 9s linear both; }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 18px; }
  .chips span { padding: 8px 14px; border-radius: 999px; background: #ffffff1c; font-weight: 600; font-size: 14px; animation: up 0.5s calc(var(--i) * 0.12s + 0.5s) var(--ease) both; }
  .endshade { position: absolute; inset: 0; background: radial-gradient(ellipse 70% 60% at 50% 50%, #000d 0%, #000a 60%, #0006 100%); }
  .final { position: absolute; inset: 0; z-index: 5; display: grid; place-content: center; justify-items: center; gap: 14px; padding: 0 32px; text-align: center; }
  .final > * { animation: up 0.8s var(--ease) both; }
  .final > :nth-child(2) { animation-delay: 0.1s; }
  .final > :nth-child(3) { animation-delay: 0.2s; }
  .final > :nth-child(4) { animation-delay: 0.3s; }
  .mark { height: 60px; }
  .mark :global(svg), .mark :global(img) { height: 60px; width: auto; }
  .final h2 { margin: 6px 0 0; font-size: clamp(32px, 5vw, 56px); letter-spacing: -0.03em; text-wrap: balance; }
  .final p { margin: 0; color: #bbb; }
  .go { height: 54px; margin-top: 10px; padding: 0 30px; border: 0; border-radius: 999px; background: #fff; color: #000; font: inherit; font-size: 16px; font-weight: 800; cursor: pointer; transition: transform 0.15s; }
  .go:active { transform: scale(0.96); }

  @media (max-width: 760px) {
    .scene { grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) auto; grid-template-areas: 'vis' 'cap'; gap: 18px; padding: calc(var(--top) + 64px) 20px max(52px, calc(env(safe-area-inset-bottom) + 40px)); }
    .shade { background: linear-gradient(#0006 0%, #0000 30%, #000c 62%, #000 100%); }
    .vis { align-self: start; }
    .room { grid-template-columns: minmax(0, 1fr); gap: 8px; }
    .room .screen { grid-row: auto; }
    .voice, .msg.third { display: none; }
    .pw { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .field { height: 50px; font-size: 16px; }
  }
  @media (max-height: 640px) and (max-width: 760px) {
    .cap p { display: none; }
  }
  /* «Анимации» выключены: сцены сменяются без движения, ход полосками остаётся. */
  .still :global(*) { animation: none !important; transition: none !important; }
  .still .fan img { opacity: 1; }
  @keyframes up { from { opacity: 0; transform: translateY(18px); } }
  @keyframes kb { from { transform: scale(1.02); } to { transform: scale(1.12) translateX(-2%); } }
  @keyframes blink { 50% { opacity: 0; } }
  @keyframes play { from { transform: scaleX(0.3); } to { transform: scaleX(0.52); } }
  @keyframes wave { 50% { transform: scaleY(0.3); } }
  @keyframes float { 0% { opacity: 0; transform: translateY(0) scale(0.6); } 15% { opacity: 1; transform: translateY(-20px) scale(1.1); } 100% { opacity: 0; transform: translateY(-180px); } }
  @keyframes drift { from { transform: rotate(-8deg) translateY(0); } to { transform: rotate(-8deg) translateY(-8%); } }
</style>
