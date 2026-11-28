<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, errorText, post, put } from '$lib/api';
  import { badges } from '$lib/social/badges.svelte';
  import { artW } from '$lib/ui/art';
  import Avatar from '$lib/ui/Avatar.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import { attention, type Attention } from './attention';
  import { PAGES, settingsHref } from './nav';
  import { parse, SUGGESTIONS, type Intent } from './talk';
  import type { Health, Status } from './types';

  // «Разговор» (28.11): управление перепиской с Nova. Nova сама пишет, что случилось; хозяин отвечает кнопкой под
  // сообщением или словами («закрой регистрацию», «кто смотрел Джокера», «позови нового зрителя»). Переписка хранится
  // в этом браузере (последние 80 сообщений) - это и журнал того, что делали.
  let { status, health, reload }: { status: Status; health: Health | null; reload: () => void } = $props();

  type Face = { name: string; avatar: number; photo: string | null; note?: string };
  type Msg = {
    id: number;
    who: 'nova' | 'me';
    at: number;
    text: string;
    todo?: Attention[];
    faces?: Face[];
    films?: { title: string; poster: string | null; href: string; people: Face[] }[];
    pages?: string[];
    copy?: string;
    install?: boolean;
  };
  const KEY = 'nova-talk';
  let msgs = $state<Msg[]>([]);
  let text = $state('');
  let busy = $state(false);
  let list: HTMLDivElement | undefined = $state();
  let seq = 0;

  function save() {
    try {
      localStorage.setItem(KEY, JSON.stringify(msgs.slice(-80)));
    } catch {}
  }
  function add(m: Omit<Msg, 'id' | 'at'>) {
    msgs.push({ ...m, id: Date.now() * 100 + (seq++ % 100), at: Date.now() });
    save();
    requestAnimationFrame(() => list?.lastElementChild?.scrollIntoView({ block: 'nearest', behavior: 'smooth' }));
  }
  const nova = (text: string, extra: Partial<Msg> = {}) => add({ who: 'nova', text, ...extra });

  const watchingFaces = (): Face[] =>
    status.watching.map((w) => ({ name: w.user, avatar: w.avatar ?? 0, photo: w.photo ?? null, note: `«${w.title}»` }));

  function greet() {
    const h = new Date().getHours();
    const hello = h < 6 ? 'Доброй ночи' : h < 12 ? 'Доброе утро' : h < 18 ? 'Добрый день' : 'Добрый вечер';
    const todo = attention(status, health, badges.wishes);
    nova(todo.length ? `${hello}. Вот что ждёт решения:` : `${hello}. Всё спокойно, дел нет.`, todo.length ? { todo } : {});
    const w = watchingFaces();
    if (w.length) nova(`Сейчас смотрят: ${w.length}.`, { faces: w });
  }

  onMount(() => {
    let saved: Msg[] = [];
    try {
      saved = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    } catch {}
    msgs = Array.isArray(saved) ? saved : [];
    // Новый день или давно не заходили - Nova здоровается и рассказывает, что случилось.
    const last = msgs.at(-1)?.at ?? 0;
    if (Date.now() - last > 3 * 3_600_000) greet();
    requestAnimationFrame(() => list?.lastElementChild?.scrollIntoView({ block: 'nearest' }));
  });

  const plural = (n: number, a: string, b: string, c: string) => {
    const x = n % 10, y = n % 100;
    return x === 1 && y !== 11 ? a : x >= 2 && x <= 4 && (y < 12 || y > 14) ? b : c;
  };
  const gb = (b: number) => `${Math.round(b / 1024 ** 3)} ГБ`;

  async function run(i: Intent) {
    switch (i.kind) {
      case 'watching': {
        const w = watchingFaces();
        return w.length ? nova(`Сейчас смотрят: ${w.length}.`, { faces: w }) : nova('Сейчас никто не смотрит.');
      }
      case 'who': {
        const r = await api<{ title: string; poster: string | null; href: string; people: Face[] }[]>(`/api/admin/watched-by?q=${encodeURIComponent(i.q)}`);
        if (!r.length) return nova(`Не нашла «${i.q}» среди того, что смотрели на Nova.`);
        return nova(r.length === 1 ? `«${r[0].title}» смотрели ${r[0].people.length} ${plural(r[0].people.length, 'человек', 'человека', 'человек')}.` : 'Нашла несколько:', { films: r });
      }
      case 'add':
        return nova('Перетащите папку или файлы прямо в окно Nova на этом компьютере - описания и постеры найдутся сами. Или укажите папку:', { pages: ['folders'] });
      case 'invite': {
        const r = await post<{ code: string; link: string | null }>('/api/admin/invites', { note: 'Из разговора', uses: 1, days: 7 });
        const link = r.link ?? `${location.origin}/join/${r.code}`;
        return nova('Ссылка на одного человека, действует 7 дней:', { copy: link });
      }
      case 'reg':
        await put('/api/admin/settings', { registration: i.open ? 'open' : 'closed' });
        return nova(i.open ? 'Регистрация открыта - любой с адресом Nova может зарегистрироваться, пока есть места.' : 'Регистрация закрыта. Добавить человека вручную или по приглашению можно всегда.', { pages: ['signup'] });
      case 'seats':
        await put('/api/admin/settings', { betaSeats: i.n });
        reload();
        return nova(i.n ? `Мест в бете: ${i.n}.` : 'Лимит мест снят.');
      case 'update': {
        const r = await post<{ update: { state: string; latest?: string | null } }>('/api/admin/update/check');
        reload();
        return r.update?.state === 'available'
          ? nova(`Вышла Nova ${r.update.latest}. Перед установкой сделаю копию базы.`, { install: true })
          : nova(`У вас последняя версия - Nova ${status.version}.`);
      }
      case 'server': {
        const sys = status.system;
        const parts = [
          `Nova ${status.version} работает`,
          `${status.titles} ${plural(status.titles, 'фильм', 'фильма', 'фильмов')} и сериалов, ${status.files} ${plural(status.files, 'файл', 'файла', 'файлов')}`,
          status.watching.length ? `смотрят ${status.watching.length}` : 'сейчас никто не смотрит',
          sys?.cpu != null ? `процессор занят на ${Math.round(sys.cpu)}%` : '',
          sys?.diskFree != null ? `на диске свободно ${gb(sys.diskFree)}` : '',
          status.publicUrl ? `зрители заходят по адресу ${status.publicUrl.replace(/^https?:\/\//, '')}` : 'из интернета Nova пока не видно',
          status.lastBackup ? `последняя копия базы - ${new Date(status.lastBackup).toLocaleString('ru-RU', { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })}` : 'копий базы ещё нет',
        ].filter(Boolean);
        return nova(parts.join(', ') + '.');
      }
      case 'backup':
        await post('/api/admin/backup');
        reload();
        return nova('Копия базы готова.');
      case 'cache': {
        const r = await post<{ freed: number }>('/api/admin/cache/clear');
        return nova(`Кэш видео очищен${r.freed ? `, освободилось ${gb(r.freed)}` : ''}.`);
      }
      case 'todo': {
        const todo = attention(status, health, badges.wishes);
        return todo.length ? nova('Вот что ждёт решения:', { todo }) : nova('Дел нет - всё спокойно.');
      }
      case 'settings':
        return i.page ? nova('Вот здесь:', { pages: [i.page] }) : nova('Настройки - обычным списком:', { pages: PAGES.map((p) => p.id) });
      case 'help':
        return nova('Пока я понимаю такие просьбы: кто смотрит или кто смотрел фильм, что нового, как дела у сервера, позвать зрителя, закрыть или открыть регистрацию, сделать копию базы, очистить кэш, обновить Nova. Ещё могу показать нужную настройку - напишите, что ищете: «почта», «интернет», «постеры».');
    }
  }

  async function say(t: string) {
    const v = t.trim();
    if (!v || busy) return;
    add({ who: 'me', text: v });
    text = '';
    busy = true;
    try {
      await run(parse(v));
    } catch (e) {
      nova(`Не получилось: ${errorText(e)}`);
    } finally {
      busy = false;
    }
  }
  async function act(a: Attention) {
    if (a.act === 'backup') return say('Сделай копию базы');
    if (a.href) goto(a.href);
  }
  async function install() {
    busy = true;
    try {
      await post('/api/admin/update/install');
      nova('Ставлю обновление. Через минуту Nova перезапустится, зрители продолжат с того же места.');
      reload();
    } catch (e) {
      nova(`Не получилось: ${errorText(e)}`);
    } finally {
      busy = false;
    }
  }
  let copied = $state('');
  async function copy(v: string) {
    try {
      await navigator.clipboard.writeText(v);
      copied = v;
      setTimeout(() => (copied = ''), 1500);
    } catch {}
  }
  function clear() {
    msgs = [];
    save();
    greet();
  }
  const page = (id: string) => PAGES.find((p) => p.id === id);
</script>

<section class="talk" aria-label="Разговор с Nova">
  <div class="list" bind:this={list} role="log" aria-live="polite">
    {#each msgs as m (m.id)}
      <div class="msg {m.who}">
        {#if m.who === 'nova'}<span class="who"><img src="/logo.svg" alt="" /></span>{/if}
        <div class="bub">
          <p>{m.text}</p>
          {#if m.todo?.length}
            <div class="todo">
              {#each m.todo as a (a.id)}
                <div class="it {a.level}"><span><b>{a.title}</b><small>{a.text}</small></span><button class="btn sm" class:primary={a.level !== 'info'} onclick={() => act(a)}>{a.label}</button></div>
              {/each}
            </div>
          {/if}
          {#if m.faces?.length}
            <div class="faces">{#each m.faces as f, k (k)}<span><Avatar avatar={f.avatar} photo={f.photo} size={44} /><b>{f.name}</b>{#if f.note}<small>{f.note}</small>{/if}</span>{/each}</div>
          {/if}
          {#each m.films ?? [] as f (f.href)}
            <a class="film" href={f.href}>
              {#if f.poster}<img src={artW(f.poster, 160)} alt="" loading="lazy" />{/if}
              <span><b>{f.title}</b><span class="mini">{#each f.people.slice(0, 8) as p, k (k)}<Avatar avatar={p.avatar} photo={p.photo} size={26} />{/each}</span><small>{f.people.map((p) => p.name).join(', ') || 'никто'}</small></span>
            </a>
          {/each}
          {#if m.pages?.length}
            <div class="pages">{#each m.pages as id (id)}{@const p = page(id)}{#if p}<a class="btn sm" href={settingsHref(id)}><Icon name={p.icon} size={14} /> {p.label}</a>{/if}{/each}</div>
          {/if}
          {#if m.copy}
            <div class="copy"><code class="selectable">{m.copy}</code><button class="btn sm primary" onclick={() => copy(m.copy!)}>{copied === m.copy ? 'Скопировано' : 'Скопировать'}</button></div>
          {/if}
          {#if m.install}<button class="btn sm primary" disabled={busy} onclick={install}><Icon name="download" size={14} /> Установить</button>{/if}
        </div>
      </div>
    {/each}
    {#if busy}<div class="msg nova"><span class="who"><img src="/logo.svg" alt="" /></span><div class="bub typing" aria-label="Nova думает"><i></i><i></i><i></i></div></div>{/if}
  </div>

  <div class="composer">
    <div class="sugg" aria-label="Подсказки">{#each SUGGESTIONS as s (s)}<button type="button" disabled={busy} onclick={() => say(s)}>{s}</button>{/each}<button type="button" class="clear" onclick={clear}>Очистить переписку</button></div>
    <form onsubmit={(e) => (e.preventDefault(), say(text))}>
      <input class="input" bind:value={text} placeholder="Напишите Nova: «кто смотрел Джокера», «закрой регистрацию»…" aria-label="Сообщение Nova" autocomplete="off" maxlength="200" />
      <button class="btn primary" disabled={busy || !text.trim()} aria-label="Отправить"><Icon name="send" size={16} /><span>Отправить</span></button>
    </form>
  </div>
</section>

<style>
  .talk { display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; max-width: 860px; margin: 0 auto; }
  .list { display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; min-height: 40vh; }
  .msg { display: flex; align-items: flex-end; gap: 10px; min-width: 0; animation: pop 0.35s var(--ease) both; }
  @keyframes pop { from { opacity: 0; transform: translateY(8px); } }
  .msg.me { justify-content: flex-end; }
  .who { display: grid; place-items: center; flex: none; width: 36px; height: 36px; border-radius: 50%; background: #fff; }
  .who img { width: 26px; filter: invert(1); }
  .bub { display: grid; gap: 10px; min-width: 0; max-width: min(640px, calc(100% - 46px)); padding: 13px 17px; border-radius: 22px 22px 22px 6px; background: #1c1c1e; font-size: 15.5px; line-height: 1.45; }
  .bub p { margin: 0; overflow-wrap: anywhere; }
  .me .bub { max-width: 85%; border-radius: 22px 22px 6px 22px; background: #fff; color: #000; font-weight: 600; }
  .todo { display: grid; gap: 6px; }
  .it { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 12px; align-items: center; padding: 10px 12px; border-radius: 14px; background: #0006; }
  .it.bad { box-shadow: inset 3px 0 0 #ff3b30; }
  .it.warn { box-shadow: inset 3px 0 0 #ffd60a; }
  .it b { display: block; font-size: 14.5px; }
  .it small { display: block; color: var(--muted); font-size: 13px; }
  .faces { display: flex; flex-wrap: wrap; gap: 14px; }
  .faces > span { display: grid; justify-items: center; gap: 2px; max-width: 110px; text-align: center; font-size: 13px; }
  .faces small { color: var(--muted); font-size: 12px; overflow-wrap: anywhere; }
  .film { display: grid; grid-template-columns: 56px minmax(0, 1fr); gap: 12px; align-items: center; padding: 8px; border-radius: 14px; background: #0006; color: inherit; }
  .film img { width: 56px; aspect-ratio: 2 / 3; object-fit: cover; border-radius: 8px; }
  .film b { display: block; }
  .film small { display: block; color: var(--muted); font-size: 13px; }
  .mini { display: flex; margin: 4px 0; }
  .mini :global(.ava) { box-shadow: 0 0 0 2px #1c1c1e; }
  .mini > :global(*:not(:first-child)) { margin-left: -6px; }
  .pages { display: flex; flex-wrap: wrap; gap: 6px; }
  .copy { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .copy code { padding: 6px 10px; border-radius: 10px; background: #0006; font-size: 13px; overflow-wrap: anywhere; }
  .typing { display: flex; gap: 5px; padding: 16px 18px; }
  .typing i { width: 7px; height: 7px; border-radius: 50%; background: #8e8e93; animation: dot 1s infinite; }
  .typing i:nth-child(2) { animation-delay: 0.15s; }
  .typing i:nth-child(3) { animation-delay: 0.3s; }
  @keyframes dot { 50% { opacity: 0.3; } }
  .composer { position: sticky; bottom: calc(12px + var(--tabbar, 0px)); display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; padding: 12px; border-radius: 26px; background: #1c1c1ef5; box-shadow: 0 18px 50px #000; z-index: 3; }
  .sugg { display: flex; gap: 8px; overflow-x: auto; scrollbar-width: none; }
  .sugg button { flex: none; height: 34px; padding: 0 14px; border: 0; border-radius: 99px; background: #ffffff14; color: #d1d1d6; font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
  .sugg button:hover:not(:disabled) { background: #ffffff26; color: #fff; }
  .sugg .clear { color: #8e8e93; }
  form { display: flex; gap: 8px; }
  form .input { flex: 1; min-width: 0; height: 48px; border-radius: 99px; }
  @media (max-width: 640px) {
    form .btn span { display: none; }
  }
</style>
