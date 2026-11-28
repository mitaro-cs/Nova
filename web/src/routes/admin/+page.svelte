<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { api, errorText } from '$lib/api';
  import Access from '$lib/admin/Access.svelte';
  import Catalog from '$lib/admin/Catalog.svelte';
  import Desk from '$lib/admin/Desk.svelte';
  import Folders from '$lib/admin/Folders.svelte';
  import HostTitleSource from '$lib/admin/HostTitleSource.svelte';
  import LoginJournal from '$lib/admin/LoginJournal.svelte';
  import ManualSources from '$lib/admin/ManualSources.svelte';
  import Metrics from '$lib/admin/Metrics.svelte';
  import { PAGES, resolve, settingsHref, VIEWS, viewHref } from '$lib/admin/nav';
  import Palette from '$lib/admin/Palette.svelte';
  import People from '$lib/admin/People.svelte';
  import Settings from '$lib/admin/Settings.svelte';
  import SourcesHealth from '$lib/admin/SourcesHealth.svelte';
  import Talk from '$lib/admin/Talk.svelte';
  import ThemeSettings from '$lib/admin/ThemeSettings.svelte';
  import type { Health, Status } from '$lib/admin/types';
  import Upkeep from '$lib/admin/Upkeep.svelte';
  import Version from '$lib/admin/Version.svelte';
  import Wishes from '$lib/admin/Wishes.svelte';
  import Wizard from '$lib/admin/Wizard.svelte';
  import ChainCheck from '$lib/discover/ChainCheck.svelte';
  import { loadCatalog } from '$lib/catalog.svelte';
  import { session } from '$lib/session.svelte';
  import { badges } from '$lib/social/badges.svelte';
  import Icon from '$lib/ui/Icon.svelte';

  // «Управление» (выбор владельца 28.11): «Монтажный стол» - главное, «Разговор» - отдельный пункт, всё остальное -
  // «Настройки» одним списком, как в телефоне: слева пункты с коротким состоянием, справа страница пункта. Ctrl K - поиск.
  const at = $derived(resolve(page.url.searchParams.get('tab'), page.url.searchParams.get('sub'), page.url.searchParams.get('page')));
  // На широком окне без выбранного пункта открыт первый; на телефоне - сначала список.
  const shown = $derived(PAGES.find((p) => p.id === (at.page ?? 'folders'))!);

  let status = $state<Status | null>(null);
  let health = $state<Health | null>(null);
  let statusError = $state('');
  let palette = $state(false);
  let find = $state('');

  function reload() {
    api<Status>('/api/admin/status').then((s) => { status = s; statusError = ''; }, (e) => { statusError = errorText(e); });
  }
  function loadHealth() {
    api<Health>('/api/admin/health').then((h) => (health = h), () => {});
  }
  onMount(() => {
    reload();
    loadHealth();
    loadCatalog();
    const t = setInterval(() => { reload(); loadHealth(); }, 30000);
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        palette = true;
      }
    };
    addEventListener('keydown', key);
    return () => {
      clearInterval(t);
      removeEventListener('keydown', key);
    };
  });

  $effect(() => {
    if (session.me && !session.me.manage) goto('/', { replace: true });
  });

  const plural = (n: number, a: string, b: string, c: string) => {
    const x = n % 10, y = n % 100;
    return x === 1 && y !== 11 ? a : x >= 2 && x <= 4 && (y < 12 || y > 14) ? b : c;
  };
  // Короткое состояние справа у пункта: видно, где что-то не так, не открывая.
  const pstate = $derived.by(() => {
    const s = status;
    const out: Record<string, { text: string; level?: 'warn' | 'bad' }> = {};
    if (!s) return out;
    out.folders = { text: `${s.files} ${plural(s.files, 'файл', 'файла', 'файлов')}` };
    out.catalog = s.unmatched ? { text: `${s.unmatched} без описания`, level: 'warn' } : { text: String(s.titles) };
    if (badges.wishes) out.wishes = { text: `${badges.wishes} ждут`, level: 'warn' };
    if (s.seats) {
      out.people = { text: String(s.seats.used) };
      out.signup = s.seats.left <= 0 ? { text: 'мест нет', level: 'warn' } : { text: `свободно ${s.seats.left}` };
    } else out.signup = { text: 'без лимита' };
    const down = (health?.sources ?? []).filter((x) => x.state === 'down').length;
    out.video = down ? { text: `${down} ${plural(down, 'сайт молчит', 'сайта молчат', 'сайтов молчат')}`, level: 'warn' } : { text: 'работает' };
    if (!s.ffmpeg || !s.ffprobe) out.player = { text: 'нет ffmpeg', level: 'bad' };
    out.net = s.publicUrl ? { text: 'работает' } : { text: 'только дома' };
    out.upkeep = s.lastBackup ? { text: `копия ${new Date(s.lastBackup).toLocaleDateString('ru-RU', { day: 'numeric', month: 'short' })}` } : { text: 'копий нет', level: 'warn' };
    out.update = s.update?.state === 'available' ? { text: 'есть новая', level: 'warn' } : { text: s.version.replace(/-beta$/, '') };
    return out;
  });
  const low = (s: string) => s.toLowerCase().replaceAll('ё', 'е');
  const pages = $derived(find.trim() ? PAGES.filter((p) => low(`${p.label} ${p.hint}`).includes(low(find.trim()))) : PAGES);
  const groups = $derived([...new Set(pages.map((p) => p.group))]);
</script>

<div class="rw-page admin">
  <header class="top">
    <div>
      <h1>Управление</h1>
      {#if status}<p class="sub"><span class="dot" class:off={!!statusError}></span>Nova {status.version} {statusError ? '· нет связи' : '· работает'}</p>{/if}
    </div>
    <button class="find" type="button" onclick={() => (palette = true)} aria-keyshortcuts="Control+K">
      <Icon name="search" size={16} /><span>Найти</span><kbd>Ctrl K</kbd>
    </button>
  </header>

  <nav class="views" aria-label="Разделы управления">
    {#each VIEWS as v (v.id)}
      <a href={viewHref(v.id)} aria-current={at.view === v.id ? 'page' : undefined} data-sveltekit-replacestate data-sveltekit-noscroll><Icon name={v.icon} size={17} />{v.label}</a>
    {/each}
  </nav>

  {#if statusError && !status}<p class="error" role="alert">Не удалось связаться с Nova: {statusError} <button class="btn sm" onclick={reload}>Повторить</button></p>{/if}

  {#if status}
    {#if at.view === 'setup'}
      <Wizard {status} {reload} window={!!session.me?.window} />
    {:else if at.view === 'desk'}
      <Desk {status} {health} {reload} />
    {:else if at.view === 'talk'}
      <Talk {status} {health} {reload} />
    {:else}
      <div class="set" class:picked={!!at.page}>
        <aside class="side">
          <label class="sfind"><Icon name="search" size={16} /><input bind:value={find} placeholder="Найти настройку" aria-label="Найти настройку" /></label>
          {#each groups as g (g)}
            <nav class="grp" aria-label={g}>
              <span class="gt">{g}</span>
              {#each pages.filter((p) => p.group === g) as p (p.id)}
                {@const st = pstate[p.id]}
                <a class="it" href={settingsHref(p.id)} aria-current={shown.id === p.id ? 'page' : undefined} data-sveltekit-replacestate data-sveltekit-noscroll>
                  <span class="ic"><Icon name={p.icon} size={16} /></span>
                  <span class="lb">{p.label}</span>
                  {#if st}<small class={st.level}>{st.text}</small>{/if}
                  <Icon name="right" size={14} />
                </a>
              {/each}
            </nav>
          {:else}
            <p class="none">Ничего не нашлось</p>
          {/each}
          <a class="wiz" href="?tab=setup"><Icon name="sparkle" size={15} /> Мастер первой настройки</a>
        </aside>

        <section class="spage" aria-labelledby="page-h">
          <a class="backlink" href={settingsHref()} data-sveltekit-replacestate><Icon name="back" size={16} /> Настройки</a>
          <h2 id="page-h">{shown.label}</h2>
          <p class="shint">{shown.hint}</p>
          <div class="body">
            {#if shown.id === 'folders'}<Folders {status} window={!!session.me?.window} {reload} />
            {:else if shown.id === 'catalog'}<Catalog sources={false} />
            {:else if shown.id === 'wishes'}<Wishes />
            {:else if shown.id === 'showcase'}<ThemeSettings />
            {:else if shown.id === 'people'}<People find={page.url.searchParams.get('find') ?? ''} seats={status.seats ?? null} />
            {:else if shown.id === 'signup'}<Settings parts={['site']} />
            {:else if shown.id === 'logins'}<section class="card pane"><LoginJournal /></section>
            {:else if shown.id === 'video'}
              <SourcesHealth {health} />
              <Settings parts={['links']} />
              <ChainCheck />
              <div id="sources"><ManualSources /></div>
              {#if session.me?.user.role === 'host'}<HostTitleSource />{/if}
            {:else if shown.id === 'meta'}<Settings parts={['meta']} />
            {:else if shown.id === 'player'}<Settings parts={['ffmpeg', 'night']} />
            {:else if shown.id === 'net'}<Access />
            {:else if shown.id === 'security'}<Settings parts={['security', 'mail']} />
            {:else if shown.id === 'upkeep'}<Upkeep {status} {reload} />
            {:else if shown.id === 'stats'}<Metrics {status} />
            {:else if shown.id === 'update'}<Version {status} {reload} />
            {/if}
          </div>
        </section>
      </div>
    {/if}
  {/if}
</div>

<Palette bind:open={palette} {reload} />

<style>
  /* «Управление» 28.11: шапка, три раздела текстом с чертой (как шапка сайта), под ними - стол, разговор или настройки.
     Настройки - список, как в телефоне: группы с тонкими линиями, у пункта значок, название, состояние и стрелка. */
  .admin { --line: #ffffff1a; max-width: 1680px; margin: auto; }
  .top { display: flex; justify-content: space-between; align-items: flex-end; gap: 16px; flex-wrap: wrap; margin-top: 8px; }
  .top h1 { margin: 0; font-size: clamp(40px, 5.4vw, 72px); font-weight: 900; letter-spacing: -0.045em; line-height: 0.95; }
  .sub { display: flex; align-items: center; gap: 8px; margin: 10px 0 0; color: var(--muted); font-weight: 600; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 0 4px #30d15826; }
  .dot.off { background: var(--danger); box-shadow: none; }
  .find { display: flex; align-items: center; gap: 10px; padding: 11px 14px 11px 18px; border: 0; border-radius: 999px; background: #ffffff12; color: var(--muted); font: inherit; font-size: 14px; cursor: pointer; transition: background 0.2s, color 0.2s; }
  .find:hover { background: #ffffff1f; color: var(--text); }
  .find kbd { padding: 3px 7px; border-radius: 6px; background: #ffffff1f; color: var(--text); font: 700 11px var(--font, inherit); }

  .views { display: flex; gap: 30px; margin: 22px 0 26px; border-bottom: 1px solid var(--line); overflow-x: auto; scrollbar-width: none; }
  .views a { position: relative; display: inline-flex; align-items: center; gap: 8px; flex: none; padding: 0 0 14px; color: #6e6e73; font-size: 18px; font-weight: 700; white-space: nowrap; transition: color 0.2s; }
  .views a:hover { color: #d1d1d6; }
  .views a[aria-current='page'] { color: var(--text); }
  .views a[aria-current='page']::after { content: ''; position: absolute; left: 0; right: 0; bottom: -1px; height: 3px; border-radius: 3px; background: #fff; }

  .set { display: grid; grid-template-columns: 340px minmax(0, 1fr); gap: 36px; align-items: start; }
  .side { position: sticky; top: 90px; display: grid; gap: 14px; }
  .sfind { display: flex; align-items: center; gap: 10px; height: 44px; padding: 0 16px; border-radius: 99px; background: #ffffff12; color: var(--muted); }
  .sfind input { flex: 1; min-width: 0; border: 0; background: none; color: var(--text); font: inherit; outline: 0; }
  .grp { display: grid; border-radius: 20px; background: #121214; overflow: hidden; }
  .gt { padding: 12px 16px 6px; color: #6e6e73; font-size: 11.5px; font-weight: 800; letter-spacing: 0.1em; text-transform: uppercase; }
  .it { display: grid; grid-template-columns: 30px minmax(0, 1fr) auto 14px; gap: 12px; align-items: center; min-height: 50px; padding: 0 14px; color: #d1d1d6; transition: background 0.15s; }
  .it + .it { box-shadow: inset 0 1px 0 var(--line); }
  .it:hover { background: #ffffff0a; }
  .it[aria-current='page'] { background: #fff; color: #000; }
  .ic { display: grid; place-items: center; width: 30px; height: 30px; border-radius: 9px; background: #ffffff1a; }
  .it[aria-current='page'] .ic { background: #000; color: #fff; }
  .lb { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .it small { color: #6e6e73; font-size: 12.5px; white-space: nowrap; }
  .it small.warn { color: #ffd60a; }
  .it small.bad { color: #ff6961; }
  .it[aria-current='page'] small { color: #0009; }
  .wiz { display: inline-flex; align-items: center; gap: 8px; padding: 6px 4px; color: var(--muted); font-size: 14px; font-weight: 600; }
  .wiz:hover { color: var(--text); }
  .none { color: var(--muted); padding: 8px 4px; margin: 0; }

  .spage { min-width: 0; }
  .spage h2 { margin: 0; font-size: clamp(30px, 3.6vw, 44px); font-weight: 900; letter-spacing: -0.04em; line-height: 1.05; }
  .spage .shint { margin: 8px 0 24px; color: var(--muted); font-size: 16px; max-width: 64ch; }
  .backlink { display: none; align-items: center; gap: 6px; margin-bottom: 14px; color: var(--muted); font-weight: 600; }

  /* Старые вкладки внутри пункта - группами, как в телефоне: карточка без рамки, заголовок группы мелким. */
  .body { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; }
  .body :global(.pane) { margin: 0; padding: 20px 22px; border: 0; border-radius: 22px; background: #121214; box-shadow: none; }
  .body :global(.pane h3) { margin: 0 0 4px; color: var(--text); font-size: 17px; font-weight: 800; letter-spacing: -0.01em; }
  .body :global(.pane .muted), .body :global(.pane .hint) { color: var(--muted); }
  .body :global(.input) { min-height: 44px; border-radius: 14px; }

  @media (max-width: 1000px) {
    .set { grid-template-columns: minmax(0, 1fr); }
    .side { position: static; }
    .set.picked .side { display: none; }
    .set:not(.picked) .spage { display: none; }
    .backlink { display: inline-flex; }
  }
  @media (max-width: 640px) {
    .find span { display: none; }
    .find kbd { display: none; }
    .find { padding: 11px; }
    .views { gap: 22px; margin-inline: calc(var(--gutter) * -1); padding-inline: var(--gutter); }
    .views a { font-size: 16px; }
    .body :global(.pane) { padding: 16px; }
  }
</style>
