<script lang="ts">
  import { fade, fly, scale } from 'svelte/transition';
  import { cubicOut, backOut } from 'svelte/easing';
  import { api, put } from '$lib/api';
  import { catalog, loadCatalog } from '$lib/catalog.svelte';
  import { motionOn } from '$lib/motion';
  import { session } from '$lib/session.svelte';
  import type { Card, ExtCard } from '$lib/types';
  import Icon from './Icon.svelte';
  import { sound, unlock } from './novaSound';

  // Знакомство после регистрации: три экрана и финал. Любимое - из подборки (популярное IMDb, а без интернета -
  // фильмы с сервера) или поиском (свои фильмы сразу, IMDb - следом). Карточка привязана к верху: экраны разной
  // высоты не дёргают её вверх-вниз, а старый экран уезжает, пока въезжает новый (без пустой карточки посередине).
  // Движение - только transform и opacity; выключатель - «Профиль → Анимации» (`no-motion`), системную настройку
  // не спрашиваем (как во всей Nova с 0.6.3).
  type Pick = { key: string; title: string; poster: string | null; year: number | null; local: number | null };
  const choices = ['Боевик', 'Приключения', 'Комедия', 'Драма', 'Фантастика', 'Фэнтези', 'Ужасы', 'Триллер', 'Детектив', 'Анимация'];
  const STEPS = 3;
  let open = $state(false);
  let step = $state(0);
  let dir = $state(1);
  let busy = $state(false);
  let error = $state('');
  let genres = $state<string[]>([]);
  let popular = $state<Pick[]>([]);
  let picked = $state<Pick[]>([]);
  let query = $state('');
  let found = $state<Pick[] | null>(null);
  let searching = $state(false);
  let finale = $state(false);
  let guide = $state<HTMLElement | null>(null);
  let finishTimer: ReturnType<typeof setTimeout> | undefined;
  let tourTimer: ReturnType<typeof setTimeout> | undefined;
  const profile = $derived(session.me?.user.profile?.id);
  const d = $derived(motionOn() ? 360 : 0);

  const norm = (s: string | null | undefined) => (s ?? '').toLowerCase().replaceAll('ё', 'е').trim();
  const fromExt = (f: ExtCard): Pick => ({ key: f.local ? `t:${f.local}` : `x:${f.id}`, title: f.title, poster: f.poster, year: f.year, local: f.local });
  const fromCard = (c: Card): Pick => ({ key: `t:${c.id}`, title: c.title, poster: c.posterLarge ?? c.poster, year: c.year, local: c.id });
  /** Без повторов: один фильм и с сервера, и из IMDb - одна карточка. */
  const unique = (list: Pick[]) => [...new Map(list.map((p) => [p.key, p])).values()];
  const ours = $derived((catalog.items ?? []).filter((c) => c.kind === 'movie' || c.kind === 'series'));
  // Подборка: популярное IMDb, недостающее - своими фильмами (без интернета IMDb нет вовсе).
  const films = $derived(unique([...popular, ...ours.filter((c) => c.poster).map(fromCard)]).slice(0, 18));
  const shown = $derived(query.trim().length > 1 && found ? found : films);
  const chosen = (p: Pick) => picked.some((x) => x.key === p.key);
  const wall = $derived(films.filter((f) => f.poster));
  const fan = $derived(wall.slice(0, 5));

  $effect(() => {
    if (!profile) return;
    try { if (sessionStorage.getItem(`nova-onboarding:${profile}`) !== '1') return; } catch { return; }
    open = true;
    void loadCatalog();
    api<{ rows: { items: ExtCard[] }[] }>('/api/discover')
      .then((r) => {
        popular = unique(r.rows.flatMap((row) => row.items).filter((f) => f.kind === 'movie').map(fromExt)).slice(0, 18);
      })
      .catch(() => {});
  });

  // Пока окно открыто, страница под ним не прокручивается, а фокус - в окне (Tab не уходит на страницу под ним).
  $effect(() => {
    if (!open) return;
    const root = document.documentElement;
    root.classList.add('ob-lock');
    return () => root.classList.remove('ob-lock');
  });
  $effect(() => {
    if (open && guide) guide.focus({ preventScroll: true });
  });

  // Поиск любого фильма: свои - сразу, IMDb - через треть секунды после последней буквы.
  $effect(() => {
    const q = query.trim();
    if (q.length < 2) {
      found = null;
      searching = false;
      return;
    }
    const n = norm(q);
    const local = ours.filter((c) => norm(c.title).includes(n) || norm(c.originalTitle).includes(n)).slice(0, 12).map(fromCard);
    found = local.length ? local : null;
    searching = true;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      api<ExtCard[]>(`/api/discover/search?q=${encodeURIComponent(q)}`, { signal: controller.signal }).then(
        (r) => {
          found = unique([...local, ...r.filter((f) => f.kind === 'movie' || f.kind === 'series').map(fromExt)]).slice(0, 24);
          searching = false;
        },
        () => {
          if (!controller.signal.aborted) {
            found = local;
            searching = false;
          }
        },
      );
    }, 350);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  });

  // Звук выбора: каждый следующий жанр - нота выше (мелодия), снять - та же нота ниже и тише.
  const toggleGenre = (g: string) => {
    unlock();
    if (genres.includes(g)) {
      sound('unselect', { k: genres.length - 1 });
      genres = genres.filter((x) => x !== g);
    } else {
      sound('select', { k: genres.length });
      genres = [...genres, g];
    }
  };
  const toggleFilm = (p: Pick) => {
    unlock();
    error = '';
    if (chosen(p)) {
      sound('unselect', { k: picked.length - 1 });
      picked = picked.filter((x) => x.key !== p.key);
    } else if (picked.length < 5) {
      sound('fave', { k: picked.length });
      picked = [...picked, p];
    } else error = 'Можно выбрать до пяти любимых произведений.';
  };

  function go(to: number) {
    if (to === step) return;
    dir = to > step ? 1 : -1;
    error = '';
    step = to;
  }
  function startTour() {
    clearTimeout(tourTimer);
    tourTimer = setTimeout(() => window.dispatchEvent(new Event('nova-tour')), d ? 500 : 0);
  }

  $effect(() => () => {
    clearTimeout(finishTimer);
    clearTimeout(tourTimer);
  });

  async function finish() {
    if (!profile || busy || finale) return;
    busy = true;
    error = '';
    try {
      for (const film of picked) {
        const result = await put<{ favorites: string[] }>('/api/me/favorites', { key: film.key, value: true });
        if (session.me) session.me.favorites = result.favorites;
      }
      try { localStorage.setItem(`nova-genres:${profile}`, JSON.stringify(genres)); } catch { /* хранилище недоступно */ }
      try { sessionStorage.removeItem(`nova-onboarding:${profile}`); } catch { /* хранилище недоступно */ }
      window.dispatchEvent(new Event('nova-preferences'));
      // Финал: галочка прорисовывается, выбранные постеры раскрываются веером, потом окно уходит и начинается экскурсия.
      finale = true;
      finishTimer = setTimeout(
        () => {
          open = false;
          finale = false;
          startTour();
        },
        d ? 2300 : 300,
      );
    } catch {
      error = 'Не удалось сохранить выбор. Проверьте соединение и попробуйте снова.';
    } finally {
      busy = false;
    }
  }
  function skip() {
    if (busy) return;
    if (profile) try { sessionStorage.removeItem(`nova-onboarding:${profile}`); } catch { /* хранилище недоступно */ }
    open = false;
    startTour();
  }
  function key(e: KeyboardEvent) {
    // Enter вне полей и кнопок - «Продолжить»; поле поиска Enter не отправляет никуда.
    if (e.key !== 'Enter' || finale || busy) return;
    const t = e.target as HTMLElement;
    if (t.closest('button, input, a')) return;
    e.preventDefault();
    if (step < STEPS - 1) go(step + 1);
    else void finish();
  }
</script>

{#if open}
  <div class="veil" transition:fade={{ duration: d }}>
    <div class="aurora" aria-hidden="true"></div>
    {#if wall.length}
      <div class="reel" aria-hidden="true" transition:fade={{ duration: d * 3 }}>
        {#each [0, 1, 2, 3] as col (col)}
          <div class="col" style:--c={col}>
            {#each [...wall, ...wall, ...wall].filter((_, i) => i % 4 === col).slice(0, 8) as film, i (film.key + ':' + i)}
              <img src={film.poster} alt="" loading="lazy" decoding="async" />
            {/each}
          </div>
        {/each}
      </div>
    {/if}
    <div class="shade" aria-hidden="true"></div>

    <div
      class="guide"
      class:done={finale}
      role="dialog"
      aria-modal="true"
      aria-label="Знакомство с Nova"
      tabindex="-1"
      bind:this={guide}
      onkeydown={key}
      in:fly={{ y: 40, duration: d + 160, easing: cubicOut }}
      out:scale={{ start: 0.94, duration: d, easing: cubicOut }}
    >
      {#if finale}
        <div class="finale" in:fade={{ duration: d / 2 }}>
          <svg viewBox="0 0 80 80" width="88" height="88" aria-hidden="true"><circle cx="40" cy="40" r="34" /><path d="M24 41l11 11 21-24" /></svg>
          <h1 class="rise" style:--i={2}>Всё готово</h1>
          <p class="rise" style:--i={3}>Подбираем кино под ваш вкус. Сейчас покажем, где что лежит.</p>
          {#if picked.some((p) => p.poster)}
            <div class="spread" aria-hidden="true">
              {#each picked.filter((p) => p.poster) as film, i (film.key)}
                <img src={film.poster} alt="" style:--i={i} style:--r="{(i - (picked.length - 1) / 2) * 9}deg" style:--x="{(i - (picked.length - 1) / 2) * 46}px" />
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        <div class="top">
          <span>Знакомство с Nova · {step + 1}/{STEPS}</span>
          <button class="skip" disabled={busy} onclick={skip}>Пропустить</button>
        </div>
        <div class="progress" aria-hidden="true">
          {#each { length: STEPS } as _, i (i)}<i class:on={i <= step}></i>{/each}
        </div>
        <div class="stage">
          {#key step}
            <div class="slide" in:fly={{ x: 56 * dir, duration: d + 80, delay: d * 0.3, easing: cubicOut }} out:fly={{ x: -40 * dir, duration: d * 0.6, easing: cubicOut }} onoutrostart={(e) => ((e.currentTarget as HTMLElement).inert = true)}>
              {#if step === 0}
                <div class="hello">
                  {#if fan.length >= 3}
                    <div class="fan" aria-hidden="true">
                      {#each fan as film, i (film.key)}
                        <img src={film.poster} alt="" style:--i={i} style:--r="{(i - (fan.length - 1) / 2) * 11}deg" style:--x="{(i - (fan.length - 1) / 2) * 52}px" style:--y="{Math.abs(i - (fan.length - 1) / 2) * 10}px" />
                      {/each}
                      <span class="symbol"><span class="ping"></span><Icon name="play" size={28} /></span>
                    </div>
                  {:else}
                    <div class="solo"><span class="symbol"><span class="ping"></span><Icon name="play" size={28} /></span></div>
                  {/if}
                </div>
                <h1>{#each ['Истории', 'становятся', 'ближе'] as word, i (word)}<span class="word" style:--i={i}>{word}</span>{' '}{/each}</h1>
                <p class="rise" style:--i={3}>Ищите фильмы, сохраняйте любимое и смотрите вместе с друзьями. Мы поможем найти то, что понравится именно вам.</p>
              {:else if step === 1}
                <h1 class="rise" style:--i={0}>Какие жанры вам нравятся?</h1>
                <p class="rise" style:--i={1}>Выберите несколько - мы покажем подходящие фильмы на главной.</p>
                <div class="choices">
                  {#each choices as genre, i (genre)}
                    <button class:on={genres.includes(genre)} aria-pressed={genres.includes(genre)} style:--i={i} onclick={() => toggleGenre(genre)}>
                      <i class="dot" aria-hidden="true"><Icon name="check" size={12} /></i>{genre}
                    </button>
                  {/each}
                </div>
                <p class="count" aria-live="polite">
                  {#key genres.length}<span in:fly={{ y: 8, duration: d / 2 }}>{genres.length ? `Выбрано: ${genres.length}` : 'Можно пропустить - выбор необязателен'}</span>{/key}
                </p>
              {:else}
                <h1 class="rise" style:--i={0}>Выберите любимые фильмы</h1>
                <p class="rise" style:--i={1}>Найдите любой фильм или выберите из подборки. Они появятся в вашем профиле, выбор необязателен.</p>
                <label class="find rise" style:--i={2}>
                  <Icon name="search" size={18} />
                  <input type="search" bind:value={query} placeholder="Название любого фильма" aria-label="Найти фильм" autocomplete="off" />
                  {#if searching}<span class="spin" aria-hidden="true"></span>{/if}
                </label>
                <div class="picked" aria-label="Выбрано">
                  {#each picked as film (film.key)}
                    <button class="chip" onclick={() => toggleFilm(film)} in:scale={{ start: 0.6, duration: d / 1.5, easing: backOut }} out:scale={{ start: 0.6, duration: d / 2 }} title="Убрать из выбранного">
                      <span class="t">{film.title}</span><Icon name="close" size={13} />
                    </button>
                  {/each}
                  {#if picked.length}<span class="left">{picked.length}/5</span>{/if}
                </div>
                {#if query.trim().length > 1 && found && !found.length && !searching}
                  <p class="note" in:fade={{ duration: d / 2 }}>Ничего не нашлось - попробуйте другое название.</p>
                {:else if query.trim().length > 1 && searching && !found}
                  <p class="note" in:fade={{ duration: d / 2 }}>Ищем в каталоге…</p>
                {/if}
                {#if shown.length}
                  {#key shown}
                    <div class="films" in:fade={{ duration: d / 2 }}>
                      {#each shown as film, i (film.key)}
                        <button class:on={chosen(film)} aria-pressed={chosen(film)} style:--i={i % 12} onclick={() => toggleFilm(film)}>
                          <span class="art">{#if film.poster}<img src={film.poster} alt="" loading="lazy" decoding="async" />{/if}</span>
                          <span class="name">{film.title}</span>
                          <i class="tick" aria-hidden="true"><Icon name="check" size={14} /></i>
                        </button>
                      {/each}
                    </div>
                  {/key}
                {:else if !query.trim() && catalog.items}
                  <p class="note">Подборка пока недоступна - найдите фильм поиском или выберите любимые позже.</p>
                {/if}
              {/if}
            </div>
          {/key}
        </div>
        {#if error}<p role="alert" class="err" in:fly={{ y: 6, duration: d / 2 }}>{error}</p>{/if}
        <div class="actions">
          {#if step > 0}<button class="btn" disabled={busy} onclick={() => go(step - 1)} in:fade={{ duration: d / 2 }}>Назад</button>{/if}
          <button class="btn primary next" disabled={busy} onclick={() => (step < STEPS - 1 ? go(step + 1) : finish())}>
            {step < STEPS - 1 ? 'Продолжить' : busy ? 'Сохраняем…' : 'Начать смотреть'}
            <span class="arrow" aria-hidden="true"><Icon name="right" size={16} /></span>
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  :global(html.ob-lock),
  :global(html.ob-lock body) {
    overflow: hidden !important;
  }
  .veil {
    position: fixed;
    inset: 0;
    z-index: 2200;
    display: grid;
    /* К верху, а не по центру: экраны разной высоты не дёргают карточку. */
    place-items: start center;
    padding: max(16px, min(11vh, 120px)) 16px 16px;
    background: #000000eb;
    overflow: hidden;
    overscroll-behavior: contain;
  }
  /* Фон: свечение и четыре колонки постеров, плывущие навстречу друг другу. Только transform и opacity. */
  .aurora {
    position: absolute;
    width: 90vmax;
    height: 90vmax;
    left: 50%;
    top: 40%;
    margin: -45vmax 0 0 -45vmax;
    background: radial-gradient(closest-side, #ffffff1c, transparent 70%);
    animation: breathe 9s ease-in-out infinite;
    pointer-events: none;
  }
  .reel {
    position: absolute;
    inset: -20% -6%;
    display: flex;
    justify-content: space-around;
    gap: clamp(10px, 3vw, 40px);
    opacity: 0.16;
    pointer-events: none;
    transform: rotate(-8deg);
  }
  .col {
    display: grid;
    align-content: start;
    gap: clamp(10px, 2vw, 24px);
    width: clamp(96px, 15vw, 220px);
    animation: drift 60s linear infinite alternate;
    animation-delay: calc(var(--c) * -9s);
    will-change: transform;
  }
  .col:nth-child(even) {
    animation-direction: alternate-reverse;
    animation-duration: 72s;
  }
  .col img {
    width: 100%;
    aspect-ratio: 2 / 3;
    border-radius: 14px;
    object-fit: cover;
    background: #111;
  }
  .shade {
    position: absolute;
    inset: 0;
    background: radial-gradient(ellipse at 50% 35%, transparent 20%, #000000b3 75%);
    pointer-events: none;
  }
  .guide {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(700px, 100%);
    max-height: calc(100dvh - max(32px, min(11vh, 120px)) - 16px);
    padding: clamp(20px, 5vw, 38px);
    border: 1px solid #ffffff24;
    border-radius: 26px;
    background: #19191be8;
    box-shadow: 0 50px 140px -30px #000;
    color: #fff;
    outline: 0;
  }
  .guide.done {
    width: min(520px, 100%);
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    color: #aaa;
    font-size: 13px;
  }
  .skip {
    padding: 6px 0;
    border: 0;
    background: none;
    color: #aaa;
    font: inherit;
    cursor: pointer;
    transition: color 0.2s;
  }
  .skip:hover {
    color: #fff;
  }
  /* Ход: три полоски, каждая заполняется слева (scaleX). */
  .progress {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
    margin: 14px 0 4px;
  }
  .progress i {
    height: 3px;
    border-radius: 2px;
    background: #ffffff1f;
    overflow: hidden;
  }
  .progress i::after {
    content: '';
    display: block;
    height: 100%;
    background: #fff;
    transform: scaleX(0);
    transform-origin: left;
    transition: transform 0.55s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .progress i.on::after {
    transform: scaleX(1);
  }
  /* Старый и новый экран - в одной клетке: пока один уезжает, другой въезжает. */
  .stage {
    display: grid;
    min-height: 0;
    flex: 1 1 auto;
    overflow-x: clip;
    overflow-y: auto;
    margin: 0 -6px;
    padding: 0 6px;
  }
  .slide {
    grid-area: 1 / 1;
    min-width: 0;
  }
  h1 {
    margin: 22px 0 10px;
    font-size: clamp(26px, 5vw, 38px);
    line-height: 1.1;
  }
  p {
    margin: 0;
    color: #bbb;
    line-height: 1.5;
  }
  .rise {
    animation: rise 0.6s cubic-bezier(0.2, 0.8, 0.2, 1) both;
    animation-delay: calc(var(--i) * 70ms + 140ms);
  }
  .word {
    display: inline-block;
    animation: rise 0.7s cubic-bezier(0.2, 0.8, 0.2, 1) both;
    animation-delay: calc(var(--i) * 120ms + 260ms);
  }
  /* Первый экран: веер постеров и знак «смотреть» поверх. */
  .hello {
    display: grid;
    place-items: center;
    height: clamp(150px, 26vh, 210px);
    margin-top: 18px;
  }
  .fan {
    position: relative;
    width: 100%;
    height: 100%;
  }
  .fan img {
    position: absolute;
    left: 50%;
    top: 50%;
    width: clamp(78px, 11vw, 104px);
    aspect-ratio: 2 / 3;
    margin: calc(clamp(78px, 11vw, 104px) * -0.75) 0 0 calc(clamp(78px, 11vw, 104px) * -0.5);
    border-radius: 12px;
    object-fit: cover;
    box-shadow: 0 18px 40px -12px #000;
    transform: translate(var(--x), var(--y)) rotate(var(--r));
    animation: deal 0.8s cubic-bezier(0.2, 0.9, 0.3, 1.15) both, bob 5s ease-in-out infinite;
    animation-delay: calc(var(--i) * 90ms + 120ms), calc(var(--i) * 0.6s + 1s);
  }
  .fan .symbol {
    position: absolute;
    left: 50%;
    top: 50%;
    margin: -30px 0 0 -30px;
    animation: pop 0.5s 0.7s cubic-bezier(0.2, 0.9, 0.3, 1.4) both;
  }
  .solo {
    display: grid;
    place-items: center;
  }
  .symbol {
    position: relative;
    display: grid;
    place-items: center;
    width: 60px;
    height: 60px;
    border-radius: 50%;
    background: #fff;
    color: #111;
    box-shadow: 0 10px 30px -6px #000;
  }
  .ping {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    border: 2px solid #fff;
    animation: ping 2.4s ease-out infinite;
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 24px 0 12px;
  }
  .choices button {
    display: inline-flex;
    align-items: center;
    padding: 10px 16px;
    border: 1px solid #4a4a4e;
    border-radius: 999px;
    background: #262628;
    color: #fff;
    font: inherit;
    cursor: pointer;
    animation: pop 0.45s cubic-bezier(0.2, 0.9, 0.3, 1.3) both;
    animation-delay: calc(var(--i) * 40ms + 200ms);
    transition: background-color 0.25s, border-color 0.25s, color 0.25s, transform 0.15s;
  }
  .choices button:hover {
    border-color: #8a8a90;
  }
  .choices button:active {
    transform: scale(0.94);
  }
  .choices button.on {
    border-color: #fff;
    background: #fff;
    color: #0a0a0a;
    animation: bump 0.35s cubic-bezier(0.2, 0.9, 0.3, 1.4);
  }
  /* Галочка выбранного жанра выезжает слева: ширина места под неё постоянная - соседи не прыгают. */
  .dot {
    display: grid;
    place-items: center;
    width: 0;
    margin-right: 0;
    opacity: 0;
    transform: scale(0.3);
    transition: opacity 0.2s, transform 0.3s cubic-bezier(0.2, 0.9, 0.3, 1.4);
  }
  .choices button.on .dot {
    width: 12px;
    margin-right: 6px;
    opacity: 1;
    transform: scale(1);
  }
  .count {
    display: grid;
    height: 22px;
    font-size: 13px;
    color: #8e8e93;
  }
  .count span {
    grid-area: 1 / 1;
  }
  .find {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 16px 0 10px;
    padding: 0 14px;
    height: 46px;
    border: 1px solid #ffffff2e;
    border-radius: 14px;
    background: #ffffff10;
    color: #aaa;
    transition: border-color 0.2s, color 0.2s;
  }
  .find:focus-within {
    border-color: #fff;
    color: #fff;
  }
  .find input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: none;
    color: #fff;
    font: inherit;
    font-size: 16px;
  }
  .spin {
    width: 16px;
    height: 16px;
    border: 2px solid #ffffff40;
    border-top-color: #fff;
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }
  .picked {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-height: 0;
    margin-bottom: 10px;
  }
  .picked:empty {
    margin: 0;
  }
  .left {
    margin-left: 4px;
    color: #8e8e93;
    font-size: 13px;
  }
  .chip .t {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip {
    display: inline-flex;
    flex: 0 1 auto;
    min-width: 0;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 5px 10px;
    border: 0;
    border-radius: 999px;
    background: #fff;
    color: #111;
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .note {
    margin: 8px 0;
    font-size: 14px;
  }
  .films {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 10px;
    padding: 4px 2px 8px;
  }
  .films button {
    position: relative;
    padding: 0 0 7px;
    border: 0;
    border-radius: 12px;
    background: #262628;
    color: #fff;
    overflow: hidden;
    cursor: pointer;
    text-align: left;
    font: inherit;
    animation: pop 0.45s cubic-bezier(0.2, 0.9, 0.3, 1.2) both;
    animation-delay: calc(var(--i) * 30ms + 120ms);
    transition: transform 0.2s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .films button:hover {
    transform: translateY(-3px);
  }
  .films button:active {
    transform: scale(0.96);
  }
  .films button.on {
    outline: 2px solid #fff;
    outline-offset: -2px;
  }
  .art {
    display: block;
    aspect-ratio: 2 / 3;
    background: linear-gradient(160deg, #2c2c30, #18181a);
    overflow: hidden;
  }
  .art img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 0.4s cubic-bezier(0.2, 0.8, 0.2, 1), opacity 0.3s;
  }
  .films button.on .art img {
    transform: scale(1.06);
    opacity: 0.7;
  }
  .name {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    padding: 5px 7px 0;
    font-size: 12px;
    line-height: 1.25;
    overflow-wrap: anywhere;
  }
  .tick {
    position: absolute;
    top: 6px;
    right: 6px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: #fff;
    color: #111;
    opacity: 0;
    transform: scale(0.4) rotate(-30deg);
    transition: opacity 0.2s, transform 0.3s cubic-bezier(0.2, 0.9, 0.3, 1.5);
  }
  button.on .tick {
    opacity: 1;
    transform: scale(1) rotate(0);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 22px;
    flex: none;
  }
  .next .arrow {
    display: inline-grid;
    margin-right: -6px;
    transition: transform 0.25s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .next:hover .arrow {
    transform: translateX(3px);
  }
  .err {
    margin-top: 12px;
    color: #ff8a8a;
  }
  .finale {
    display: grid;
    justify-items: center;
    text-align: center;
    padding: 20px 0 8px;
  }
  .finale h1 {
    margin-top: 18px;
  }
  .finale svg {
    fill: none;
    stroke: #fff;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    animation: pop 0.5s cubic-bezier(0.2, 0.9, 0.3, 1.4) both;
  }
  .finale circle {
    stroke-dasharray: 214;
    stroke-dashoffset: 214;
    animation: draw 0.7s 0.1s ease forwards;
  }
  .finale path {
    stroke-dasharray: 60;
    stroke-dashoffset: 60;
    animation: draw 0.45s 0.65s ease forwards;
  }
  .spread {
    position: relative;
    width: 100%;
    height: 150px;
    margin-top: 22px;
  }
  .spread img {
    position: absolute;
    left: 50%;
    top: 10px;
    width: 84px;
    margin-left: -42px;
    aspect-ratio: 2 / 3;
    border-radius: 10px;
    object-fit: cover;
    box-shadow: 0 16px 36px -10px #000;
    transform: translateX(var(--x)) rotate(var(--r));
    animation: deal 0.7s cubic-bezier(0.2, 0.9, 0.3, 1.2) both;
    animation-delay: calc(var(--i) * 110ms + 0.9s);
  }
  :global(.no-motion) .aurora,
  :global(.no-motion) .col,
  :global(.no-motion) .ping,
  :global(.no-motion) .word,
  :global(.no-motion) .rise,
  :global(.no-motion) .fan img,
  :global(.no-motion) .fan .symbol,
  :global(.no-motion) .spread img,
  :global(.no-motion) .finale svg,
  :global(.no-motion) .spin,
  :global(.no-motion) .choices button,
  :global(.no-motion) .films button {
    animation: none;
  }
  :global(.no-motion) .finale circle,
  :global(.no-motion) .finale path {
    animation: none;
    stroke-dashoffset: 0;
  }
  :global(.no-motion) .progress i::after {
    transition: none;
  }
  @media (max-width: 560px) {
    .veil {
      padding: max(12px, env(safe-area-inset-top)) 10px max(12px, env(safe-area-inset-bottom));
    }
    .guide {
      max-height: calc(100dvh - 24px);
      border-radius: 22px;
    }
    .films {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .fan img {
      width: 74px;
      margin: -55px 0 0 -37px;
    }
  }
  @keyframes breathe {
    50% {
      transform: scale(1.15);
      opacity: 0.7;
    }
  }
  @keyframes drift {
    from {
      transform: translateY(-14%);
    }
    to {
      transform: translateY(14%);
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(16px);
    }
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.85);
    }
  }
  @keyframes bump {
    40% {
      transform: scale(1.08);
    }
  }
  @keyframes deal {
    from {
      opacity: 0;
      transform: translate(0, 40px) rotate(0deg) scale(0.8);
    }
  }
  @keyframes bob {
    50% {
      transform: translate(var(--x), calc(var(--y) - 6px)) rotate(var(--r));
    }
  }
  @keyframes ping {
    from {
      transform: scale(1);
      opacity: 0.8;
    }
    to {
      transform: scale(1.7);
      opacity: 0;
    }
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes draw {
    to {
      stroke-dashoffset: 0;
    }
  }
</style>
