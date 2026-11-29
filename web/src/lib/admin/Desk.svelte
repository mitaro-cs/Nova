<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, errorText, post } from '$lib/api';
  import { badges } from '$lib/social/badges.svelte';
  import { artW } from '$lib/ui/art';
  import Avatar from '$lib/ui/Avatar.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import { toast } from '$lib/ui/toast.svelte';
  import { attention } from './attention';
  import type { Day, DayEvent, Health, Status } from './types';

  // «Монтажный стол» (выбор владельца 28.11): день Nova таймлайном. У каждого зрителя дорожка, просмотр - клип с кадром
  // фильма; ниже нагрузка компьютера и события (регистрации, просьбы, ошибки, копии базы, новые фильмы). Белая линия -
  // «сейчас»; её можно тянуть назад, и монитор сверху покажет, кто что смотрел в ту минуту. Под таймлайном - дела.
  let { status, health, reload }: { status: Status; health: Health | null; reload: () => void } = $props();

  const DAY = 86_400_000;
  const tz = -new Date().getTimezoneOffset();
  let back = $state(0);
  let day = $state<Day | null>(null);
  let error = $state('');
  let t = $state<number | null>(null);
  let tl: HTMLDivElement | undefined = $state();

  const ymd = (ms: number) => {
    const d = new Date(ms);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  };
  function load() {
    const date = ymd(Date.now() - back * DAY);
    api<Day>(`/api/admin/day?tz=${tz}&date=${date}`).then(
      (d) => {
        day = d;
        error = '';
        // Сегодня линия идёт за «сейчас», если её не тянули.
        if (t === null || t > d.to || t < d.from) t = null;
      },
      (e) => (error = errorText(e)),
    );
  }
  $effect(() => {
    void back;
    t = null;
    load();
    if (back) return;
    const timer = setInterval(load, 30_000);
    return () => clearInterval(timer);
  });

  const today = $derived(back === 0);
  const end = $derived(day ? (today ? Math.min(day.now, day.to) : day.to) : 0);
  const at = $derived(day ? (t ?? (today ? end : day.from + 21 * 3_600_000)) : 0);
  const frac = (ms: number) => (day ? Math.min(1, Math.max(0, (ms - day.from) / DAY)) : 0);
  const hm = (ms: number) => new Date(ms).toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' });
  const title = $derived(
    today ? 'Сегодня' : back === 1 ? 'Вчера' : new Date(Date.now() - back * DAY).toLocaleDateString('ru-RU', { weekday: 'long', day: 'numeric', month: 'long' }),
  );
  const dateLine = $derived(new Date(Date.now() - back * DAY).toLocaleDateString('ru-RU', { day: 'numeric', month: 'long' }));

  // Кто смотрел в выбранную минуту.
  const onAir = $derived(
    (day?.viewers ?? []).flatMap((v) => v.clips.filter((c) => at >= c.from - 30_000 && at <= c.to + 30_000).map((c) => ({ ...c, person: v.person }))),
  );
  // События около выбранной минуты: одинаковые - одной строкой («Добавлены фильмы: 9»).
  const KIND: Record<string, string> = { added: 'Добавлены фильмы', signup: 'Новые зрители', wish: 'Просьбы', login: 'Неверные пароли', error: 'Ошибки', backup: 'Копии базы' };
  const near = $derived.by(() => {
    const list = (day?.events ?? []).filter((e) => Math.abs(e.at - at) < 30 * 60_000);
    const by = new Map<string, DayEvent[]>();
    for (const e of list) by.set(e.kind, [...(by.get(e.kind) ?? []), e]);
    return [...by.values()].map((g) =>
      g.length === 1
        ? { ...g[0], sub: hm(g[0].at) }
        : { ...g[0], text: `${KIND[g[0].kind] ?? 'События'}: ${g.length}`, sub: g.slice(0, 3).map((e) => e.text.replace(/^[^«]*«|».*$/g, '')).join(', ') + (g.length > 3 ? '…' : '') },
    );
  });
  const shot = $derived(onAir.find((c) => c.backdrop)?.backdrop ?? null);
  // Нет широкого кадра - постер справа на мониторе.
  const cover = $derived(shot ? null : (onAir.find((c) => c.poster)?.poster ?? null));

  function scrub(e: PointerEvent) {
    if (!tl || !day) return;
    const r = tl.getBoundingClientRect();
    const lab = parseFloat(getComputedStyle(tl).getPropertyValue('--lab')) || 0;
    const f = Math.min(1, Math.max(0, (e.clientX - r.left - lab - 14) / (r.width - lab - 28)));
    t = Math.min(end, day.from + f * DAY);
  }
  let dragging = false;
  function down(e: PointerEvent) {
    if ((e.target as HTMLElement).closest('a, button')) return;
    dragging = true;
    tl?.setPointerCapture(e.pointerId);
    scrub(e);
  }
  function key(e: KeyboardEvent) {
    if (!day) return;
    const step = e.shiftKey ? 60 * 60_000 : 5 * 60_000;
    const set = (v: number) => {
      e.preventDefault();
      t = Math.min(end, Math.max(day!.from, v));
    };
    if (e.key === 'ArrowLeft') set(at - step);
    else if (e.key === 'ArrowRight') set(at + step);
    else if (e.key === 'Home') set(day.from);
    else if (e.key === 'End') set(end);
  }

  // Нагрузка: линия по точкам раз в 5 минут.
  const loadPath = $derived.by(() => {
    if (!day?.load.length) return '';
    return day.load.map(([ms, cpu], i) => `${i ? 'L' : 'M'}${(frac(ms) * 1000).toFixed(1)},${(100 - Math.min(96, cpu)).toFixed(1)}`).join('');
  });
  const GLYPH: Record<string, string> = { signup: '+', wish: '★', login: '!', added: '▲', backup: '↓', error: '!' };
  // События ближе 70 минут друг к другу (на узком таймлайне это меньше ширины метки) - одна метка с числом (в демо и после большой загрузки фильмы добавляются разом).
  const RANK = { info: 0, warn: 1, bad: 2 } as const;
  const pins = $derived.by(() => {
    const out: { at: number; list: DayEvent[] }[] = [];
    for (const e of day?.events ?? []) {
      const last = out.at(-1);
      if (last && e.at - last.at < 70 * 60_000) last.list.push(e);
      else out.push({ at: e.at, list: [e] });
    }
    return out.map((g) => {
      const level = g.list.reduce<DayEvent['level']>((l, e) => (RANK[e.level] > RANK[l] ? e.level : l), 'info');
      const hrefs = new Set(g.list.map((e) => e.href));
      return { ...g, level, href: hrefs.size === 1 ? (g.list[0].href ?? undefined) : undefined, glyph: g.list.length > 1 ? String(g.list.length) : (GLYPH[g.list[0].kind] ?? '•'), text: g.list.map((e) => `${hm(e.at)} · ${e.text}`).join('\n') };
    });
  });

  // Дела - те же, что в «Разговоре».
  const items = $derived(attention(status, health, badges.wishes));
  async function act(a: (typeof items)[number]) {
    if (a.act === 'backup') {
      try {
        await post('/api/admin/backup');
        toast('Копия базы готова');
        reload();
      } catch (e) {
        toast(errorText(e));
      }
    } else if (a.href) goto(a.href);
  }
  const evHref = (e: DayEvent) => e.href ?? undefined;
</script>

<section class="desk" aria-label="Монтажный стол">
  <header class="bar">
    <div class="day">
      <button class="nav" aria-label="Предыдущий день" disabled={back >= 30} onclick={() => back++}><Icon name="back" size={18} /></button>
      <h2>{title}{#if back <= 1}<small>{dateLine}</small>{/if}</h2>
      <button class="nav" aria-label="Следующий день" disabled={today} onclick={() => back--}><Icon name="right" size={18} /></button>
    </div>
    {#if today && day}<span class="live" class:on={status.watching.length}><i></i>{status.watching.length ? `Смотрят: ${status.watching.length}` : 'Сейчас никто не смотрит'}</span>{/if}
  </header>
  {#if error}<p class="error" role="alert">Не удалось загрузить день: {error}</p>{/if}

  <div class="now">
    <div class="monitor">
      {#if shot}<img src={artW(shot, 1280)} alt="" decoding="async" />{:else if cover}<img class="cover" src={artW(cover, 342)} alt="" decoding="async" />{/if}
      <!-- До загрузки дня - ничего не утверждаем («никто не смотрит» было неправдой, пока данные не пришли). -->
      {#if day}
        <div>
          <span class="tc">{hm(at)}</span>
          <small>{today && t === null ? 'Сейчас' : hm(at)}{onAir[0] ? ` · ${onAir[0].person.name} смотрит «${onAir[0].title}»` : ' · никто не смотрит'}</small>
        </div>
      {/if}
    </div>
    <div class="moment">
      <h3>В эту минуту</h3>
      {#if !day && !error}<div class="sk" aria-hidden="true"><i></i><i></i></div>{:else}
      {#each onAir as c (c.person.id + ':' + c.from)}
        <a class="line" href={c.href ?? undefined}>
          <Avatar avatar={c.person.avatar} photo={c.person.photo} size={40} />
          <span><b>{c.person.name} · «{c.title}»</b><small>{c.label ? c.label + ' · ' : ''}{Math.max(1, Math.round((Math.min(at, c.to) - c.from) / 60_000))} мин с начала</small></span>
        </a>
      {:else}
        <p class="quiet">Никто не смотрит.</p>
      {/each}{/if}
      {#each near as e (e.at + e.text)}
        <a class="line ev" href={evHref(e)}><span class="pin {e.level}" aria-hidden="true">{GLYPH[e.kind] ?? '•'}</span><span><b>{e.text}</b><small>{e.sub}</small></span></a>
      {/each}
    </div>
  </div>

  <div class="tl-wrap">
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="tl"
      bind:this={tl}
      role="slider"
      tabindex="0"
      aria-label="Время дня"
      aria-valuemin={0}
      aria-valuemax={1440}
      aria-valuenow={Math.round(frac(at) * 1440)}
      aria-valuetext={day ? hm(at) : ''}
      onpointerdown={down}
      onpointermove={(e) => dragging && scrub(e)}
      onpointerup={() => (dragging = false)}
      onpointercancel={() => (dragging = false)}
      onkeydown={key}
    >
      <div class="ruler" aria-hidden="true">{#each Array.from({ length: 13 }, (_, i) => i * 2) as h (h)}<span class:odd={h % 4 !== 0} style:left="{(h / 24) * 100}%">{String(h).padStart(2, '0')}:00</span>{/each}</div>
      {#each day?.viewers ?? [] as v (v.person.id)}
        <div class="track">
          <span class="lab"><Avatar avatar={v.person.avatar} photo={v.person.photo} size={26} /><span>{v.person.name}</span></span>
          {#each v.clips as c (c.from)}
            <a
              class="clip"
              href={c.href ?? undefined}
              title="{c.title}{c.label ? ', ' + c.label : ''} · {hm(c.from)}-{hm(c.to)}"
              style:left="{frac(c.from) * 100}%"
              style:width="max(6px, {(frac(c.to) - frac(c.from)) * 100}%)"
              style:background-image={c.backdrop || c.poster ? `url(${artW(c.backdrop ?? c.poster, 342)})` : undefined}
            ><span>{c.title}</span></a>
          {/each}
        </div>
      {:else}
        <div class="track empty"><span class="lab"></span><span class="none">{day ? (today ? 'Сегодня ещё никто не смотрел' : 'В этот день никто не смотрел') : 'Загружаем день…'}</span></div>
      {/each}
      {#if loadPath}
        <div class="track sys">
          <span class="lab"><span class="ic"><Icon name="pulse" size={15} /></span><span>Нагрузка</span></span>
          <svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true"><path d="{loadPath}L{(frac(day!.load.at(-1)![0]) * 1000).toFixed(1)},100L{(frac(day!.load[0][0]) * 1000).toFixed(1)},100Z" class="area" /><path d={loadPath} class="ln" /></svg>
        </div>
      {/if}
      <div class="track sys">
        <span class="lab"><span class="ic"><Icon name="flag" size={15} /></span><span>События</span></span>
        {#each pins as g (g.at)}
          {#if g.href}
            <a class="pin {g.level}" href={g.href} title={g.text} aria-label={g.text} style:left="{frac(g.at) * 100}%">{g.glyph}</a>
          {:else}
            <button type="button" class="pin {g.level}" title={g.text} aria-label={g.text} style:left="{frac(g.at) * 100}%" onclick={() => (t = Math.min(end, g.at))}>{g.glyph}</button>
          {/if}
        {/each}
      </div>
      {#if day}<span class="head" style:--f={frac(at)} aria-hidden="true"></span>{/if}
    </div>
  </div>
  <p class="hint">Белая линия - {today && t === null ? 'сейчас' : hm(at)}. Потяните её или нажимайте ← →, чтобы отмотать день. Журнал просмотров ведётся с версии 2.1.14.</p>

  <section class="todo" aria-labelledby="todo-h">
    <h2 id="todo-h">Дела {#if items.length}<small>{items.length}</small>{/if}</h2>
    {#each items as a (a.id)}
      <div class="row {a.level}">
        <span class="mark" aria-hidden="true"></span>
        <span class="txt"><b>{a.title}</b><small>{a.text}</small></span>
        <button class="btn sm" class:primary={a.level !== 'info'} onclick={() => act(a)}>{a.label}</button>
      </div>
    {:else}
      <p class="calm">Дел нет - всё спокойно.</p>
    {/each}
  </section>
</section>

<style>
  .desk { display: grid; gap: 18px; --lab: 128px; }
  .bar { display: flex; justify-content: space-between; align-items: center; gap: 14px; flex-wrap: wrap; }
  .day { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .day h2 { display: flex; align-items: baseline; gap: 10px; margin: 0; font-size: clamp(24px, 3vw, 34px); font-weight: 900; letter-spacing: -0.03em; text-transform: capitalize; }
  .day h2 small { color: var(--muted); font-size: 16px; font-weight: 600; letter-spacing: 0; text-transform: none; }
  .nav { display: grid; place-items: center; width: 40px; height: 40px; border: 0; border-radius: 50%; background: #ffffff14; color: var(--text); cursor: pointer; transition: background 0.2s; }
  .nav:hover:not(:disabled) { background: #ffffff26; }
  .nav:disabled { opacity: 0.35; cursor: default; }
  .live { display: inline-flex; align-items: center; gap: 8px; padding: 8px 14px; border-radius: 99px; background: #ffffff12; color: var(--muted); font-size: 14px; font-weight: 700; }
  .live i { width: 8px; height: 8px; border-radius: 50%; background: #6e6e73; }
  .live.on { color: var(--text); }
  .live.on i { background: #ff3b30; box-shadow: 0 0 0 4px #ff3b3033; }

  .now { display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr); gap: 18px; }
  .monitor { position: relative; display: grid; align-content: end; width: 100%; min-height: 280px; aspect-ratio: 16 / 8; max-height: 440px; padding: 22px; border-radius: 24px; overflow: hidden; background: radial-gradient(ellipse at 30% 20%, #1c1c1f, #0a0a0b 70%); isolation: isolate; }
  .monitor img { position: absolute; inset: 0; z-index: -2; width: 100%; height: 100%; max-width: none; object-fit: cover; }
  .monitor img.cover { left: auto; right: 0; width: auto; height: 100%; aspect-ratio: 2 / 3; mask-image: linear-gradient(90deg, #0000, #000 40%); }
  .monitor::after { content: ''; position: absolute; inset: 0; z-index: -1; background: linear-gradient(0deg, #000e, #0000 62%); }
  .tc { display: block; font-size: clamp(44px, 6vw, 76px); font-weight: 900; line-height: 1; letter-spacing: -0.05em; font-variant-numeric: tabular-nums; }
  .monitor small { display: block; margin-top: 6px; color: #d1d1d6; font-size: 15px; }
  .moment { display: grid; align-content: start; gap: 8px; min-width: 0; }
  .moment h3 { margin: 4px 0 4px; color: var(--faint, #6e6e73); font-size: 12px; font-weight: 800; letter-spacing: 0.1em; text-transform: uppercase; }
  .line { display: grid; grid-template-columns: 40px minmax(0, 1fr); gap: 12px; align-items: center; padding: 10px; border-radius: 16px; background: #121214; color: inherit; transition: background 0.2s; }
  .line:hover { background: #1c1c1e; }
  .line b { display: block; font-size: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .line small { color: var(--muted); font-size: 13px; }
  .line.ev .pin { position: static; margin: 0 auto; }
  .quiet { margin: 0; padding: 10px; color: var(--muted); }

  .tl-wrap { overflow-x: auto; border-radius: 22px; border: 1px solid #ffffff1a; background: #0a0a0b; scrollbar-width: thin; }
  .tl { position: relative; min-width: 760px; padding: 8px 14px 12px calc(var(--lab) + 14px); outline: 0; touch-action: pan-y; user-select: none; cursor: ew-resize; }
  .tl:focus-visible { box-shadow: inset 0 0 0 2px #fff; border-radius: 22px; }
  .ruler { position: relative; height: 26px; margin-bottom: 6px; border-bottom: 1px solid #ffffff1a; }
  .ruler span { position: absolute; top: 4px; transform: translateX(-50%); color: #6e6e73; font-size: 11px; font-variant-numeric: tabular-nums; }
  .track { position: relative; height: 44px; margin: 6px 0; }
  .lab { position: absolute; top: 0; bottom: 0; left: calc(var(--lab) * -1); width: calc(var(--lab) - 10px); display: flex; align-items: center; gap: 8px; color: #d1d1d6; font-size: 13px; font-weight: 700; overflow: hidden; white-space: nowrap; }
  .lab > span:last-child { overflow: hidden; text-overflow: ellipsis; }
  .lab .ic { display: grid; place-items: center; width: 26px; height: 26px; border-radius: 50%; background: #ffffff14; flex: none; }
  .clip { position: absolute; top: 4px; bottom: 4px; display: flex; align-items: center; min-width: 6px; border-radius: 10px; overflow: hidden; background: #2c2c2e center / cover; box-shadow: inset 0 0 0 1px #ffffff2e; color: #fff; transition: transform 0.2s var(--ease); }
  .clip:hover { transform: translateY(-2px); z-index: 1; }
  .clip span { width: 100%; padding: 0 8px; background: #0009; font-size: 11px; font-weight: 700; line-height: 36px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .none { display: flex; align-items: center; height: 100%; color: #6e6e73; font-size: 14px; }
  .sys svg { position: absolute; inset: 4px 0; width: 100%; height: calc(100% - 8px); }
  .sys .area { fill: #ffffff14; }
  .sys .ln { fill: none; stroke: #ffffffa0; stroke-width: 1.5; vector-effect: non-scaling-stroke; }
  .pin { position: absolute; top: 8px; display: grid; border: 0; padding: 0; font: inherit; cursor: pointer; place-items: center; width: 28px; height: 28px; margin-left: -14px; border-radius: 50%; background: #2c2c2e; box-shadow: 0 0 0 2px #0a0a0b; color: #fff; font-size: 13px; font-weight: 800; transition: transform 0.2s var(--ease); }
  .pin:hover { transform: scale(1.15); z-index: 1; }
  .pin.warn { background: #ffd60a; color: #000; }
  .pin.bad { background: #ff3b30; }
  .head { position: absolute; top: 0; bottom: 0; left: calc(var(--lab) + 14px + (100% - var(--lab) - 28px) * var(--f)); width: 2px; margin-left: -1px; background: #fff; pointer-events: none; z-index: 2; }
  .head::before { content: ''; position: absolute; top: 2px; left: -6px; width: 14px; height: 14px; border-radius: 4px; background: #fff; }
  .hint { margin: -6px 0 0; color: #6e6e73; font-size: 13px; }

  .todo { display: grid; gap: 10px; margin-top: 10px; }
  .todo h2 { display: flex; align-items: baseline; gap: 10px; margin: 0 0 4px; font-size: 22px; font-weight: 800; letter-spacing: -0.02em; }
  .todo h2 small { color: #6e6e73; font-size: 15px; }
  .row { display: grid; grid-template-columns: 10px minmax(0, 1fr) auto; gap: 16px; align-items: center; padding: 16px 18px; border-radius: 20px; background: #121214; }
  .mark { width: 10px; height: 10px; border-radius: 50%; background: #6e6e73; }
  .row.warn .mark { background: #ffd60a; }
  .row.bad .mark { background: #ff3b30; }
  .txt { min-width: 0; }
  .txt b { display: block; font-size: 16px; }
  .txt small { display: block; color: var(--muted); font-size: 13.5px; }
  .calm { margin: 0; padding: 18px; border-radius: 20px; background: #121214; color: var(--muted); }

  @media (max-width: 860px) {
    .now { grid-template-columns: minmax(0, 1fr); }
    .monitor { min-height: 220px; aspect-ratio: auto; }
  }
  @media (max-width: 640px) {
    .desk { --lab: 44px; }
    .lab > span:last-child { display: none; }
    .tl { min-width: 640px; }
    .ruler .odd { display: none; }
    .row { grid-template-columns: 10px minmax(0, 1fr); }
    .row .btn { grid-column: 2; justify-self: start; }
  }
  .sk { display: grid; gap: 10px; }
  .sk i { display: block; height: 52px; border-radius: 14px; background: #ffffff0f; animation: skp 1.4s ease-in-out infinite; }
  .sk i:nth-child(2) { animation-delay: .2s; opacity: .7; }
  @keyframes skp { 50% { opacity: .45; } }
</style>
