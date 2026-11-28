<script lang="ts">
  import { replaceState } from '$app/navigation';
  import { page } from '$app/state';
  import { api } from '$lib/api';
  import Poster from '$lib/discover/Poster.svelte';
  import type { Card, ExtCard } from '$lib/types';
  import Icon from '$lib/ui/Icon.svelte';
  import Select from '$lib/ui/Select.svelte';
  import Wide from '$lib/ui/Wide.svelte';
  import { untrack } from 'svelte';
  import { catalog, loadCatalog } from '$lib/catalog.svelte';
  import { matches } from '$lib/library';
  import { isAnime } from '$lib/library';
  import { genreRu } from '$lib/genres';
  import { count } from '$lib/fmt';
  import Loading from '$lib/ui/Loading.svelte';
  import { personHref } from '$lib/people';

  // Поиск: своё (сразу) и IMDb - всё остальное (страница фильма - /ext). Поле - своё состояние:
  // раньше оно бралось из адреса и при быстром наборе теряло буквы (адрес отставал от ввода).
  let text = $state(untrack(() => page.url.searchParams.get('q') ?? ''));
  let items = $state<Card[] | null>(null);
  let found = $state<ExtCard[] | null>(null);
  // Запрос - жанр («фантастика»): сервер присылает его в заголовке, подпись ряда - по нему.
  let genreName = $state<string | null>(null);
  let searching = $state(false);
  const query = $derived(text.trim());
  let kind = $state<'all' | 'movie' | 'series' | 'anime' | 'people'>('all');
  const scope = $derived(kind === 'people' ? 'people' : 'titles');
  let persons = $state<{id:string; name:string; description?:string; role:string}[]>([]);
  let year = $state('');
  let rating = $state('');
  let genre = $state('');
  let sort = $state('relevance');
  let failure = $state('');
  function reset() { year = ''; rating = ''; genre = ''; sort = 'relevance'; }
  const cache = new Map<string, ExtCard[]>();
  const RATINGS = [{ value: '', label: 'Любой' }, ...[5, 6, 7, 8, 9].map((n) => ({ value: String(n), label: `${n} и выше` }))];
  const SORTS = [
    { value: 'relevance', label: 'По совпадению' },
    { value: 'rating', label: 'По рейтингу' },
    { value: 'year', label: 'Сначала новые' },
    { value: 'title', label: 'По названию' },
  ];
  const genres = $derived([...new Set([...(items ?? []).flatMap((c) => c.genres), ...(found ?? []).flatMap((c) => c.genres)].map(genreRu))].sort((a,b) => a.localeCompare(b,'ru')));
  function refine<T extends Card | ExtCard>(cards: T[]): T[] {
    const rows = cards.filter((c) => (kind === 'all' || (kind === 'anime' ? isAnime(c) : c.kind === kind)) && (!year || c.year === Number(year)) && (!rating || c.rating != null && c.rating >= Number(rating)) && (!genre || c.genres.some((g) => genreRu(g) === genre)));
    if (sort !== 'relevance') rows.sort((a,b) => sort === 'title' ? a.title.localeCompare(b.title,'ru') : sort === 'year' ? (b.year ?? 0)-(a.year ?? 0) : (b.rating ?? 0)-(a.rating ?? 0));
    return rows;
  }
  const localResults = $derived(refine(items ?? []));
  const externalResults = $derived(refine(found ?? []));
  $effect(() => { loadCatalog(); });

  // «Афиша» (выбор владельца 28.11): наверху наклонённая стена постеров (своё и подборки IMDb) медленно едет; при наборе
  // подходящие постеры загораются, остальные гаснут, горящий постер - ссылка на фильм. Ниже - табло «Смотрят на Nova»
  // (буквы перещёлкиваются) и жанры высокими афишами. Фильтры - под кнопкой «Фильтры» в поле.
  const compact = typeof matchMedia !== 'undefined' && matchMedia('(max-width: 640px)').matches;
  let showFilters = $state(false);
  type Pick = { key: string; title: string; items: ExtCard[] };
  let picks = $state<Pick[]>([]);
  const CATEGORIES = ['Боевики', 'Комедии', 'Драмы', 'Триллеры', 'Фантастика', 'Ужасы', 'Мелодрамы', 'Детективы', 'Приключения', 'Фэнтези', 'Мультфильмы', 'Криминал', 'Документальные', 'Военные'];
  /** Жанр плитки → как он записан у фильмов. */
  const TILE_GENRES: [string, string][] = [['Боевики', 'Боевик'], ['Фантастика', 'Фантастика'], ['Комедии', 'Комедия'], ['Триллеры', 'Триллер'], ['Драмы', 'Драма'], ['Фэнтези', 'Фэнтези']];
  const low = (v: string | null | undefined) => (v ?? '').toLowerCase().replaceAll('ё', 'е');

  // Стена: свои фильмы с постером и подборки IMDb, без повторов; у каждого - строка для «загорания» при наборе.
  type Spot = { key: string; href: string; poster: string; title: string; hay: string };
  const pool = $derived.by(() => {
    const out = new Map<string, Spot>();
    for (const c of catalog.items ?? []) {
      if (!c.poster) continue;
      out.set(`t${c.id}`, { key: `t${c.id}`, href: `/title/${c.id}`, poster: c.poster, title: c.title, hay: low([c.title, c.originalTitle, c.director, c.year, ...c.genres.map(genreRu)].filter(Boolean).join(' ')) });
    }
    for (const r of picks) for (const e of r.items) {
      if (!e.poster || (e.local && out.has(`t${e.local}`))) continue;
      out.set(`x${e.id}`, { key: `x${e.id}`, href: e.local ? `/title/${e.local}` : `/ext/${e.id}`, poster: e.poster, title: e.title, hay: low([e.title, e.original, e.year, ...e.genres.map(genreRu)].filter(Boolean).join(' ')) });
    }
    return [...out.values()].slice(0, 63);
  });
  const COLS = compact ? 5 : 9;
  // Колонка - свой набор постеров дважды подряд: едет на половину своей высоты и незаметно повторяется.
  const columns = $derived.by(() => {
    if (pool.length < 6) return [];
    return Array.from({ length: COLS }, (_, c) => {
      let list = pool.filter((_, i) => i % COLS === c);
      for (let k = 1; list.length < 6; k++) list = [...list, ...pool.filter((_, i) => i % COLS === (c + k) % COLS)];
      return list.slice(0, 8);
    });
  });
  const words = $derived(low(query).split(/\s+/).filter((w) => w.length > 1));
  const lit = $derived(words.length ? new Set(pool.filter((p) => words.every((w) => p.hay.includes(w))).map((p) => p.key)) : null);
  const litList = $derived(lit ? pool.filter((p) => lit.has(p.key)) : []);
  const filtersOn = $derived(kind !== 'all' || !!year || !!rating || !!genre || sort !== 'relevance');

  // Табло «Смотрят на Nova за неделю»; пока никто не смотрел - популярное IMDb с оценкой.
  type Row = { title: string; right: string; href: string };
  let top = $state<{ card?: Card; ext?: ExtCard; viewers: number }[] | null>(null);
  $effect(() => {
    let live = true;
    api<NonNullable<typeof top>>('/api/top/week').then((t) => live && (top = t), () => live && (top = []));
    return () => { live = false; };
  });
  const board = $derived.by((): { title: string; unit: string; rows: Row[] } | null => {
    if (top === null) return null;
    const ours = top.flatMap((t): Row[] => {
      const c = t.card ?? t.ext;
      if (!c) return [];
      return [{ title: c.title, right: String(t.viewers), href: t.card ? `/title/${t.card.id}` : `/ext/${t.ext!.id}` }];
    });
    if (ours.length >= 3) return { title: 'Смотрят на Nova за неделю', unit: 'зрителей', rows: ours.slice(0, 5) };
    const world = picks.flatMap((r) => r.items).filter((e, i, a) => e.rating && a.findIndex((x) => x.id === e.id) === i).slice(0, 5);
    return world.length >= 3 ? { title: 'Популярно в мире', unit: 'IMDb', rows: world.map((e) => ({ title: e.title, right: e.rating!.toFixed(1), href: e.local ? `/title/${e.local}` : `/ext/${e.id}` })) } : null;
  });
  const FLAP = 13;
  const flapText = (t: string, n: number) => t.toUpperCase().replaceAll('Ё', 'Е').padEnd(n, ' ').slice(0, n);

  // Жанры - высокие афиши: кадр первого своего фильма жанра (или постер), число своих фильмов.
  const tiles = $derived(TILE_GENRES.map(([name, g]) => {
    const own = (catalog.items ?? []).filter((c) => c.genres.some((x) => genreRu(x) === g));
    const shot = own.find((c) => c.backdropSmall || c.backdrop);
    const ext = picks.flatMap((r) => r.items).find((e) => e.poster && e.genres.some((x) => genreRu(x) === g));
    return { name, art: shot?.backdropSmall ?? shot?.backdrop ?? own.find((c) => c.poster)?.poster ?? ext?.poster ?? null, count: own.length };
  }));
  const total = $derived(catalog.items?.length ?? 0);
  $effect(() => {
    let live = true;
    api<{ rows: Pick[] }>('/api/discover').then((f) => {
      if (!live) return;
      // У подборок часто один и тот же первый фильм: каждой берём первый постер, которого ещё не было.
      const used = new Set<string>();
      picks = f.rows.flatMap((r) => {
        const first = r.items.find((e) => e.poster && !used.has(e.poster));
        if (!first) return [];
        used.add(first.poster!);
        return [{ ...r, items: [first, ...r.items.filter((e) => e !== first)] }];
      }).slice(0, 8);
    }, () => {});
    return () => { live = false; };
  });

  $effect(() => {
    const q = query;
    const target = scope;
    persons = [];
    // Своё - и по жанру («драма» находит драмы), как горят постеры на стене.
    items = catalog.items?.filter((c) => matches(c, q) || (q.length > 2 && c.genres.some((g) => low(genreRu(g)).startsWith(low(q).slice(0, Math.max(3, q.length - 2)))))) ?? null;
    found = null;
    searching = false;
    failure = '';
    if (!q) return;
    const hit = cache.get(q.toLocaleLowerCase('ru'));
    if (hit && target !== 'people') { found = hit; return; }
    let live = true;
    const controller = new AbortController();
    let updateTimer = 0;
    const t = setTimeout(() => {
      try {
        replaceState(`/search?q=${encodeURIComponent(q)}`, {});
      } catch {
        // роутер ещё не готов - адрес не важен
      }
      if (!catalog.items) api<Card[]>(`/api/titles?sort=rating&q=${encodeURIComponent(q)}`, { signal: controller.signal }).then(
        (r) => live && (items = r),
        () => live && (items = []),
      );
      if (q.length < 2) return void (found = []);
      searching = true;
      if (target === 'people') {
        api<typeof persons>(`/api/discover/search?q=${encodeURIComponent(q)}&scope=people`, { signal: controller.signal }).then((r) => { if (live) persons = r; }, () => { if (live) failure = 'Не удалось загрузить людей кино'; }).finally(() => { if (live) { searching = false; found = []; } });
        return;
      }
      let refreshing=false;
      const load=()=>api<ExtCard[]>('/api/discover/search?q='+encodeURIComponent(q),{signal:controller.signal,headersReceived:(h)=>{refreshing=h.get('x-nova-refreshing')==='1';const g=h.get('x-nova-genre');genreName=g?decodeURIComponent(g.replace(/\+/g,' ')):null;}})
        .then((r)=>{if(!live)return;const incoming=r.filter((e)=>!e.local);const old=found??[];const map=new Map(incoming.map((e)=>[e.id,e]));const seen=new Set(old.map((e)=>e.id));found=[...old.map((e)=>map.get(e.id)??e),...incoming.filter((e)=>!seen.has(e.id))];if(cache.size>=24)cache.delete(cache.keys().next().value!);if(!refreshing)cache.set(q.toLocaleLowerCase('ru'),found);if(refreshing)updateTimer=window.setTimeout(load,2500);},()=>{if(live){found=found??[];failure='Не удалось связаться с каталогом. Попробуйте ещё раз.';}})
        .finally(()=>{if(live)searching=false;});
      void load();
    }, 250);
    return () => {
      live = false;
      controller.abort();
      clearTimeout(updateTimer);
      clearTimeout(t);
    };
  });
</script>

<div class="search-root">
  <section class="af" aria-label="Поиск">
    {#if columns.length}
      <div class="wall" aria-hidden="true">
        <div class="tilt" style:--cols={COLS}>
          {#each columns as col, c (c)}
            <div class="wc" class:up={c % 2 === 1} style:--d="{40 + c * 4}s">
              {#each [...col, ...col] as spot, i (spot.key + ':' + i)}
                <a href={spot.href} tabindex="-1" class:lit={lit?.has(spot.key)} class:dim={lit && !lit.has(spot.key)}><img src={spot.poster} alt="" loading="lazy" decoding="async" /></a>
              {/each}
            </div>
          {/each}
        </div>
      </div>
    {/if}
    <div class="af-c">
      {#if total}<span class="kick">Сегодня в Nova {count(total, 'фильм и сериал', 'фильма и сериала', 'фильмов и сериалов')}</span>{/if}
      <h1>Что посмотрим?</h1>
      <form class="big" role="search" onsubmit={(e) => e.preventDefault()}>
        <Icon name="search" size={22} />
        <!-- svelte-ignore a11y_autofocus -->
        <input type="search" placeholder={compact ? 'Фильм, актёр или тема' : 'Фильм, актёр, режиссёр или тема'} bind:value={text} autofocus={!compact} aria-label="Поиск" />
        <button type="button" class="tune" class:on={filtersOn} aria-label="Фильтры" aria-expanded={showFilters} onclick={() => (showFilters = !showFilters)}><Icon name="sliders" size={20} /><span>Фильтры</span></button>
      </form>
      <p class="found" aria-live="polite">
        {#if !query}Начните печатать - подходящие постеры загорятся
        {:else if litList.length}Горит {litList.length}: {litList.slice(0, 3).map((p) => `«${p.title}»`).join(', ')}{litList.length > 3 ? ` и ещё ${litList.length - 3}` : ''}
        {:else}На стене не нашлось - ищем во всём кино ниже{/if}
      </p>
    </div>
  </section>

  <div class="tools" class:open={showFilters}>
    <nav class="filters" aria-label="Тип результатов">
      {#each [{ id: 'all', label: 'Всё' }, { id: 'movie', label: 'Фильмы' }, { id: 'series', label: 'Сериалы' }, { id: 'anime', label: 'Аниме' }, { id: 'people', label: 'Люди кино' }] as option (option.id)}
        <button class="chip" class:on={kind === option.id} onclick={() => kind = option.id as typeof kind}><Icon name={option.id === 'all' ? 'grid' : option.id === 'movie' ? 'film' : option.id === 'series' ? 'tv' : option.id === 'people' ? 'users' : 'star'} size={14} />{option.label}</button>
      {/each}
    </nav>
    <div class="refine" aria-label="Фильтры поиска">
      <label>Год<input type="text" inputmode="numeric" maxlength="4" placeholder="Любой" bind:value={year} /></label>
      <label>Рейтинг<Select label="Рейтинг" variant="inline" bind:value={rating} options={RATINGS} /></label>
      <label>Жанр<Select label="Жанр" variant="inline" bind:value={genre} options={[{ value: '', label: 'Все жанры' }, ...genres.map((g) => ({ value: g, label: g }))]} /></label>
      <label>Порядок<Select label="Порядок" variant="inline" bind:value={sort} options={SORTS} /></label>
      <button type="button" class="chip reset" onclick={reset}>Сбросить</button>
    </div>
  </div>

  <div class="below">
  {#if failure}<p role="status">{failure}</p>{/if}
  {#if searching}<Loading compact label="Ищем в русских и международных каталогах" />{/if}
  {#if !query}
    <div class="af-row">
      {#if board}
        <section class="board" aria-label={board.title}>
          <div class="s-head"><h2>{board.title}</h2><span>{board.unit}</span></div>
          {#each board.rows as row, i (row.href)}
            <a class="brow" href={row.href} style:--i={i}>
              <span class="bn">{i + 1}</span>
              <span class="flaps" aria-label={row.title}>{#each flapText(row.title, FLAP) as ch, k (k)}<i class="fl" style:--k={k + i * 3} aria-hidden="true">{ch === ' ' ? ' ' : ch}</i>{/each}</span>
              <span class="flaps right" aria-label={row.right}>{#each flapText(row.right, 4) as ch, k (k)}<i class="fl" style:--k={k + i * 3 + FLAP} aria-hidden="true">{ch}</i>{/each}</span>
            </a>
          {/each}
        </section>
      {/if}
      <section class="genres" aria-label="Жанры">
        <div class="s-head"><h2>Жанры</h2><a href="/discover">Весь каталог</a></div>
        <div class="g-grid">
          {#each tiles as t, i (t.name)}
            <button type="button" class="g-tile" style:--i={i} onclick={() => (text = t.name)}>
              {#if t.art}<img src={t.art} alt="" loading="lazy" decoding="async" />{/if}
              <b>{t.name}</b>{#if t.count}<small>{count(t.count, 'фильм', 'фильма', 'фильмов')} на Nova</small>{/if}
            </button>
          {/each}
        </div>
      </section>
    </div>
    <section class="more" aria-label="Категории">
      <div class="s-head"><h2>Ещё жанры</h2></div>
      <div class="cats">{#each CATEGORIES.filter((c) => !TILE_GENRES.some(([n]) => n === c)) as g (g)}<button type="button" onclick={() => (text = g)}>{g}</button>{/each}</div>
    </section>
  {/if}
  {#if query}
    {#if kind === 'people'}
      <div class="persons">{#each persons as p (p.id)}<a href={personHref({name:p.name,job:p.role,id:p.id})}><Icon name="user" size={28} /><div><b>{p.name}</b><p class="muted">{p.description ?? 'Фильмография и биография'}</p></div><Icon name="right" size={16} /></a>{/each}</div>
      {#if !searching && !failure && !persons.length}<div class="empty">Никого не нашли. Попробуйте полное имя.</div>{/if}
    {:else}
    {#if localResults.length}
      <section class="res" aria-label="На Nova">
        <h2 class="rw-h2">На Nova</h2>
        <div class="grid">
          {#each localResults as card, i (card.id)}<Wide {card} {i} />{/each}
        </div>
      </section>
    {/if}
    {#if externalResults.length}
      <section class="res" aria-label="Все фильмы и сериалы">
        <h2 class="rw-h2">{genreName ? `Жанр: ${genreName} - самое известное` : 'Все фильмы и сериалы'}</h2>
        <div class="posters">{#each externalResults as card, i (card.id)}<Poster {card} {i} />{/each}</div>
      </section>
    {:else if items === null || found === null || searching}
      <div class="posters">{#each Array(6) as _, i (i)}<span class="ph skeleton"></span>{/each}</div>
    {:else if !localResults.length}
      <div class="nothing"><Icon name="search" size={40} /> По запросу «{query}» ничего нет</div>
    {/if}
    {/if}
  {/if}
  </div>
</div>

<style>
  /* ===== «Афиша»: стена постеров ===== */
  .search-root { padding-bottom: 40px; }
  .af {
    position: relative;
    display: grid;
    place-items: center;
    height: clamp(460px, 64vh, 660px);
    margin: 0 var(--gutter);
    border-radius: 34px;
    overflow: hidden;
    isolation: isolate;
    background: #050506;
  }
  .wall { position: absolute; inset: 0; z-index: -2; perspective: 1400px; overflow: hidden; }
  .tilt {
    position: absolute;
    inset: -30% -12%;
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    gap: 14px;
    transform: rotateX(26deg) rotateZ(-8deg) scale(1.05);
    transform-origin: 50% 40%;
  }
  .wc { display: grid; gap: 14px; align-content: start; animation: drift var(--d) linear infinite; will-change: transform; }
  .wc.up { animation-direction: reverse; }
  .wc a { display: block; border-radius: 12px; overflow: hidden; pointer-events: none; opacity: 0.4; transition: opacity 0.35s var(--ease), transform 0.35s var(--ease); }
  .wc img { display: block; width: 100%; aspect-ratio: 2 / 3; object-fit: cover; background: #151517; }
  .wc a.dim { opacity: 0.07; }
  .wc a.lit { opacity: 1; transform: scale(1.06); pointer-events: auto; box-shadow: 0 0 0 2px #fff, 0 20px 50px #000; }
  .af::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: radial-gradient(ellipse 58% 52% at 50% 50%, #000e 0%, #000a 55%, #0000 100%), linear-gradient(0deg, #000 0%, #0000 22%, #0000 82%, #000 100%);
    pointer-events: none;
  }
  .af-c { display: grid; justify-items: center; gap: 16px; width: min(760px, 100%); padding: 0 20px; text-align: center; }
  .kick { padding: 6px 14px; border-radius: 999px; background: #ffffff1f; color: #d1d1d6; font-size: 13px; font-weight: 700; animation: up 0.6s var(--ease) both; }
  h1 { margin: 0; font-size: clamp(40px, 7vw, 96px); font-weight: 900; letter-spacing: -0.05em; line-height: 0.92; animation: up 0.7s 0.06s var(--ease) both; }
  .found { margin: 0; min-height: 1.5em; color: #d1d1d6; font-weight: 600; }
  .big {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 64px;
    padding: 0 8px 0 10px;
    border: 1px solid #ffffff38;
    border-radius: 999px;
    background: #101012e6;
    color: var(--muted);
    animation: up 0.7s 0.12s var(--ease) both;
    transition: border-color 0.2s;
  }
  .big:focus-within { border-color: #fff; }
  .big > :global(svg:first-child) { box-sizing: content-box; flex: none; padding: 11px; border-radius: 50%; background: #fff; color: #0a0a0b; }
  .big input { flex: 1; min-width: 0; border: 0; outline: none; background: none; color: var(--text); font: inherit; font-size: 18px; }
  .tune { display: inline-flex; align-items: center; gap: 8px; height: 46px; padding: 0 16px; border: 0; border-radius: 999px; background: #ffffff14; color: #e4e4e7; font: inherit; font-size: 14px; font-weight: 600; cursor: pointer; transition: background 0.2s; }
  .tune:hover { background: #ffffff24; }
  .tune.on { background: #fff; color: #0a0a0b; }

  /* Фильтры - под стеной, по кнопке. */
  .tools { display: none; gap: 10px; flex-wrap: wrap; align-items: center; margin: 14px var(--gutter) 0; }
  .tools.open { display: flex; animation: up 0.35s var(--ease) both; }
  .filters { display: inline-flex; flex-wrap: wrap; gap: 6px; padding: 5px; border-radius: 999px; border: 1px solid #ffffff1a; background: #0c0c0e; }
  .filters :global(.chip) { gap: 7px; border: 0; background: none; color: #c4c4cc; }
  .filters :global(.chip.on) { background: #fff; color: #0a0a0b; }
  .refine { display: inline-flex; flex-wrap: wrap; gap: 8px; }
  .refine label { display: flex; align-items: center; gap: 8px; padding: 6px 8px 6px 14px; border: 1px solid #ffffff24; border-radius: 999px; background: #141416; color: var(--muted); font-size: 12px; min-width: 0; }
  .refine input { width: 65px; max-width: 160px; height: 30px; padding: 0 12px; border: 0; border-radius: 999px; background: #ffffff14; color: #fff; font: inherit; }
  .reset { align-self: center; }

  .below { display: grid; gap: 26px; margin: 30px var(--gutter) 0; }
  .s-head { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; margin-bottom: 14px; }
  .s-head h2 { margin: 0; font-size: 22px; font-weight: 800; letter-spacing: -0.02em; }
  .s-head a, .s-head span { color: var(--muted); font-size: 14px; font-weight: 600; }
  .s-head a:hover { color: #fff; }
  .af-row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.25fr); gap: 40px; align-items: start; }

  /* Табло, как на вокзале: каждая буква сначала перещёлкивается (CSS-анимация по --k), потом встаёт на место. */
  .board { display: grid; gap: 8px; }
  .board .s-head { margin-bottom: 6px; }
  .brow { display: grid; grid-template-columns: 30px minmax(0, 1fr) auto; gap: 12px; align-items: center; padding: 10px 12px; border-radius: 16px; background: #0d0d0f; color: #fff; transition: background 0.2s, transform 0.25s var(--ease); }
  .brow:hover { background: #18181b; transform: translateX(4px); }
  .bn { font-size: 22px; font-weight: 900; color: #5b5b63; text-align: center; font-variant-numeric: tabular-nums; }
  .flaps { display: flex; gap: 3px; overflow: hidden; }
  .fl {
    display: inline-grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 32px;
    border-radius: 4px;
    background: linear-gradient(#1f1f22 0 49%, #000 49% 51%, #1a1a1c 51%);
    color: #f2f2f2;
    font: 800 17px/1 ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
    font-style: normal;
    white-space: pre;
    animation: flap 0.5s calc(var(--k) * 28ms + 200ms) steps(5) both;
  }
  .right .fl { width: 18px; color: #d4d4d8; }

  .g-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
  .g-tile {
    position: relative;
    display: grid;
    align-content: end;
    justify-items: start;
    aspect-ratio: 3 / 4;
    max-width: 100%;
    padding: 16px;
    border: 0;
    border-radius: 22px;
    overflow: hidden;
    isolation: isolate;
    background: #151517;
    color: #fff;
    font: inherit;
    text-align: left;
    cursor: pointer;
    animation: up 0.6s calc(var(--i) * 60ms + 150ms) var(--ease) both;
  }
  .g-tile img { position: absolute; inset: 0; z-index: -2; width: 100%; height: 100%; object-fit: cover; transition: transform 0.7s var(--ease); }
  .g-tile:hover img { transform: scale(1.07); }
  .g-tile::after { content: ''; position: absolute; inset: 0; z-index: -1; background: linear-gradient(0deg, #000e 10%, #0000 65%); }
  .g-tile b { max-width: 100%; font-size: clamp(20px, 2.1vw, 34px); font-weight: 900; letter-spacing: -0.045em; line-height: 0.95; hyphens: auto; }
  .g-tile small { margin-top: 6px; color: #d1d1d6; font-size: 12px; }

  .cats { display: flex; flex-wrap: wrap; gap: 10px; }
  .cats button { height: 44px; padding: 0 20px; border: 1px solid #ffffff1a; border-radius: 999px; background: #141416; color: #fff; font: inherit; font-size: 15px; font-weight: 600; cursor: pointer; transition: background 0.2s; }
  .cats button:hover { background: #1f1f22; }

  .res { display: grid; }
  .persons { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 300px), 1fr)); gap: 16px; }
  .persons a { display: flex; gap: 16px; align-items: center; border: 1px solid var(--line); border-radius: 18px; padding: 20px; background: var(--surface-2); }
  .persons a div { min-width: 0; flex: 1; }
  .persons p { margin: 8px 0 0; font-size: 12px; }
  .nothing { display: flex; flex-direction: column; align-items: center; gap: 12px; padding: 40px 0; color: var(--muted); }
  .posters { display: grid; grid-template-columns: repeat(auto-fill, minmax(calc(var(--pw) - 8px), 1fr)); gap: 20px 14px; }
  .ph { aspect-ratio: 2 / 3; border-radius: 12px; }
  @media (min-width: 1001px) { .posters { grid-template-columns: repeat(6, minmax(0, 1fr)); } }
  @media (max-width: 1000px) { .af-row { grid-template-columns: minmax(0, 1fr); } }
  @media (max-width: 640px) {
    .af { height: 440px; margin: 0; border-radius: 0 0 28px 28px; padding-top: env(safe-area-inset-top); }
    .tilt { inset: -30% -30%; }
    .big { height: 52px; padding: 0 6px 0 6px; }
    .big > :global(svg:first-child) { padding: 8px; }
    .big input { font-size: 17px; }
    .tune { width: 42px; height: 40px; padding: 0; justify-content: center; }
    .tune span { display: none; }
    .fl { width: 17px; height: 26px; font-size: 13px; }
    .right .fl { width: 14px; }
    .g-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .posters { grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 16px 10px; }
    .refine label { flex: 1 1 40%; flex-direction: column; align-items: stretch; gap: 6px; border-radius: 14px; }
    .refine label :global(.select.inline) { display: block; width: 100%; }
    .refine input { width: 100%; max-width: none; box-sizing: border-box; }
  }
  @keyframes drift { from { transform: translateY(0); } to { transform: translateY(-50%); } }
  @keyframes up { from { opacity: 0; transform: translateY(16px); } }
  @keyframes flap { 0% { opacity: 0; transform: rotateX(90deg); } 40% { opacity: 1; } 100% { transform: none; } }
  :global(.no-motion) .wc, :global(.no-motion) .fl, :global(.no-motion) .g-tile, :global(.no-motion) .kick, :global(.no-motion) h1, :global(.no-motion) .big { animation: none; }
</style>
