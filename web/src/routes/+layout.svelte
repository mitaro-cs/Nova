<script lang="ts">
  import '../app.css';
  import type { Component } from 'svelte';
  import '$lib/ui/rewind.css';
  import { afterNavigate, beforeNavigate, goto } from '$app/navigation';
  import { lockZoom, restoreScroll, scrolledBy, touchShell } from '$lib/scroll';
  import Loading from '$lib/ui/Loading.svelte';
  import { applyMotion } from '$lib/motion';
  import { holidayOn } from '$lib/holiday.svelte';
  import { installDiag } from '$lib/diag';
  import { page, navigating } from '$app/state';
  import Ask from '$lib/ui/Ask.svelte';
  import Header from '$lib/ui/Header.svelte';
  import RoomByLink from '$lib/links/RoomByLink.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import ConsentGate from '$lib/ui/ConsentGate.svelte';
  import Logo from '$lib/ui/Logo.svelte';
  import Toasts from '$lib/ui/Toasts.svelte';
  import { toast } from '$lib/ui/toast.svelte';
  import { count } from '$lib/fmt';
  import { loadMe, net, session } from '$lib/session.svelte';

  let { children } = $props();

  const AUTH = ['/login', '/join', '/register', '/forgot-password', '/reset-password', '/verify-email', '/legal'];
  const path = $derived(page.url.pathname);
  const auth = $derived(AUTH.some((p) => path.startsWith(p)));
  // Пока человек не принял политику и правила, сервис закрыт (страницы документов открыты).
  const gate = $derived(!!session.me?.legal?.needed && !auth);
  const bare = $derived(auth || path.startsWith('/watch') || path.startsWith('/room'));

  $effect(() => {
    if (auth || session.me) {
      session.loading = false;
      return;
    }
    loadMe().then((me) => {
      const here = location.pathname + location.search;
      if (!me && !AUTH.some((p) => location.pathname.startsWith(p))) {
        goto(`/login?next=${encodeURIComponent(here)}`, { replace: true });
      }
    });
  });

  $effect(() => {
    document.title = session.me?.site.name ?? 'Nova';
  });

  // Esc никогда не выводит окно приложения на Mac из полноэкранного режима (необработанный Esc
  // WebKit отдаёт системе). Окна и меню закрываются своими обработчиками, плеер - выходит в сервис.
  $effect(() => {
    const hold = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented) return;
      e.preventDefault();
      // Без стандартного действия окно <dialog> само не закроется - закрываем верхнее.
      const open = [...document.querySelectorAll<HTMLDialogElement>('dialog[open]')].pop();
      open?.dispatchEvent(new Event('cancel', { cancelable: true })) && open.close();
    };
    window.addEventListener('keydown', hold);
    return () => window.removeEventListener('keydown', hold);
  });

  // Телефон и планшет: масштабировать щипком нельзя, а прокручивается `body` (см. app.css) - SvelteKit этого не
  // знает, поэтому новую страницу открываем сверху, а по «Назад» возвращаем место, где стояли.
  $effect(() => lockZoom());
  // Заставка входа грузится только тем, кто её ещё не видел в этой сессии (бюджет JS главной).
  let IntroView = $state<Component<any> | null>(null);
  // Знакомство и экскурсия - тоже не с первым кодом страницы: подгружаются чуть позже, экскурсия - и сразу по событию.
  let GuideView = $state<Component<any> | null>(null);
  let TourView = $state<Component<any> | null>(null);
  const loadTour = () => import('$lib/ui/Tour.svelte').then((m) => (TourView = m.default));
  $effect(() => {
    if (!session.me) return;
    // Только что зарегистрировался - знакомство сразу, а не через полторы секунды после главной. (Хранилище
    // недоступно - сессии нет вовсе: вход тоже живёт в хранилище браузера.)
    const t = setTimeout(() => {
      void import('$lib/ui/Onboarding.svelte').then((m) => (GuideView = m.default));
      void loadTour();
    }, sessionStorage[`nova-onboarding:${session.me.user.profile?.id}`] ? 0 : 1500);
    // Нажали «Экскурсия» раньше, чем она подгрузилась: догружаем и повторяем событие.
    const early = () => {
      if (TourView) return;
      void loadTour().then(() => setTimeout(() => window.dispatchEvent(new Event('nova-tour')), 60));
    };
    window.addEventListener('nova-tour', early);
    return () => {
      clearTimeout(t);
      window.removeEventListener('nova-tour', early);
    };
  });
  // Заставка - «Тушь» (выбор владельца 25.11). Выключить - INTRO = false.
  const INTRO = true;
  $effect(() => {
    if (!INTRO || !session.me || navigator.webdriver || IntroView) return;
    let seen = false;
    try {
      seen = sessionStorage.getItem('nova-intro') === '1';
    } catch {
      /* без хранилища - покажем */
    }
    if (!seen) void import('$lib/ui/Intro.svelte').then((m) => (IntroView = m.default));
  });
  // Салют «Праздника» в полночь 1 января: таймер ставится только 31 декабря, код салюта грузится к самой полночи.
  // Один раз за год (`nova-salute-<год>`), не поверх фильма и комнаты. `?salute` - показать сразу (проверка вида).
  let SaluteView = $state<Component<any> | null>(null);
  const showSalute = () => void import('$lib/ui/Salute.svelte').then((m) => (SaluteView = m.default));
  $effect(() => {
    if (!holidayOn()) return;
    if (page.url.searchParams.has('salute')) return showSalute();
    const now = new Date();
    if (now.getMonth() !== 11 || now.getDate() !== 31) return;
    const year = now.getFullYear() + 1;
    const key = `nova-salute-${year}`;
    const t = setTimeout(() => {
      try {
        if (localStorage.getItem(key)) return;
        localStorage.setItem(key, '1');
      } catch {
        /* без хранилища - покажем */
      }
      const p = location.pathname;
      if (p.startsWith('/watch') || p.startsWith('/room')) return;
      showSalute();
    }, new Date(year, 0, 1).getTime() - now.getTime());
    return () => clearTimeout(t);
  });
  // Место на странице - на всех устройствах (25.11): «Назад» и возврат на раздел вкладкой (Главная, Подбор, Каталог,
  // Моё, Поиск, профиль) открывают то же место, остальные переходы - сверху. Повторный клик по своей вкладке - наверх.
  const places = new Map<string, number>();
  const placeOf = (u: URL) => u.pathname + u.search;
  const SECTIONS = ['/', '/feed', '/discover', '/my', '/search', '/lists'];
  const section = (u: URL) => SECTIONS.includes(u.pathname) || u.pathname.startsWith('/people/');
  beforeNavigate(({ from }) => {
    if (from?.url) places.set(placeOf(from.url), scrolledBy());
  });
  afterNavigate(({ type, from, to }) => {
    if (!to?.url || type === 'enter' || (from?.url && placeOf(from.url) === placeOf(to.url))) return;
    const back = type === 'popstate' || (type === 'link' && section(to.url));
    const top = back ? (places.get(placeOf(to.url)) ?? 0) : 0;
    if (top) restoreScroll(top);
    else if (touchShell()) document.body.scrollTop = 0;
  });

  // Навигация без искусственной задержки: пока открывается страница, старая лишь тускнеет (мгновенный
  // отклик на нажатие), а появление новой задано в app.css и у героя фильма.
  const leaving = $derived(!!navigating.to);
  $effect(() => applyMotion());
  // Необработанные ошибки страницы - в журнал приложения («Управление → Обзор»).
  $effect(() => installDiag());

  // Окно приложения хоста: перетаскивают файлы - подсказка, бросили - что сделано.
  let dragging = $state(false);
  $effect(() => {
    if (!session.me?.window) return;
    const drag = (e: Event) => (dragging = !!(e as CustomEvent<boolean>).detail);
    const drop = (e: Event) => {
      const d = (e as CustomEvent<{ folders: string[]; files: number; skipped: number }>).detail;
      const parts = [];
      if (d.folders.length) parts.push(`подключено ${count(d.folders.length, 'папка', 'папки', 'папок')}`);
      if (d.files) parts.push(`копируем ${count(d.files, 'файл', 'файла', 'файлов')}`);
      if (d.skipped && !parts.length) parts.push('это уже на сайте или не видео');
      toast(parts.join(', ').replace(/^./, (c) => c.toUpperCase()) || 'Ничего не добавлено', 5000);
    };
    addEventListener('fsfy-drag', drag);
    addEventListener('fsfy-drop', drop);
    return () => {
      removeEventListener('fsfy-drag', drag);
      removeEventListener('fsfy-drop', drop);
    };
  });

  const full = $derived(/^\/chats\/\d/.test(path));
</script>

{#if navigating.to}<div class="navigation-progress" role="status" aria-label="Открываем страницу"></div>{/if}
<Ask />
<Toasts />

{#if dragging}
  <div class="dropping" aria-hidden="true">
    <div>
      <Icon name="download" size={40} />
      <b>Отпустите, чтобы добавить</b>
      <span>Папки подключатся как есть, файлы скопируются в свою папку</span>
    </div>
  </div>
{/if}

{#if net.down}
  <div class="down" role="status">
    <Icon name="offline" size={18} /> Сервер Nova сейчас недоступен - фильмы вернутся, когда он включится
  </div>
{/if}

{#if gate}
  <ConsentGate />
{:else if bare}
  {@render children()}
{:else if session.me}
  {#if IntroView}<IntroView />{/if}
  <RoomByLink />
  <Header />
  <main class:leaving>{@render children()}</main>
  {#if !full}
    <footer>
      <div class="top">
        <a href="/" aria-label="На главную"><Logo /></a>
        <nav aria-label="Ссылки">
          <a href="/?tab=movies">Фильмы</a>
          <a href="/?tab=series">Сериалы</a>
          <a href="/?tab=anime">Аниме</a>
          <a href="/discover">Обзор</a>
          <a href="/my">Подборки</a>
          <a href="/people">Люди</a>
          <a href="/chats">Чаты</a>
          <a href="/profile">Профиль</a>
        </nav>
      </div>
      <p class="faint">
        © {new Date().getFullYear()} {session.me.site.name} - хорошие истории становятся ближе · {session.me.site.version}
      </p>
      <p class="legal-links"><a href="/legal/terms">Правила использования</a><a href="/legal/privacy">Конфиденциальность</a></p>
    </footer>
  {/if}
{:else if session.loading}
  <div class="boot"><Loading label="Готовим ваш кинозал" /></div>
{/if}
<!-- Знакомство и экскурсия - поверх любой страницы, и плеера тоже: шаги «Плеер» и «Смотреть вместе» идут на /watch,
     где своей шапки нет (`bare`), и раньше экскурсия там просто исчезала. Грузятся только у вошедшего. -->
{#if GuideView}<GuideView />{/if}
{#if TourView}<TourView />{/if}
{#if SaluteView}<SaluteView done={() => (SaluteView = null)} />{/if}

<style>
  .navigation-progress { position:fixed;z-index:1000;top:0;left:0;width:40%;height:2px;background:#fff;box-shadow:0 0 8px #ffffff50;animation:navigation-slide .7s ease-in-out infinite alternate;pointer-events:none; }
  @keyframes navigation-slide { from {transform:translateX(-30%)} to {transform:translateX(180%)} }
  /* Подвал всегда ниже первого экрана: пока страница грузится, он не прыгает вниз (CLS). */
  main {
    min-height: 100dvh;
    transition: opacity 0.18s ease-out;
  }
  main.leaving {
    opacity: 0.55;
  }
  :global(.no-motion) main {
    transition: none;
  }
  :global(.no-motion) main.leaving {
    opacity: 1;
  }
  footer {
    display: grid;
    gap: 18px;
    max-width: 1060px;
    margin: 64px auto 0;
    padding: 30px var(--gutter) calc(28px + var(--tabbar));
    font-size: 13px;
  }
  footer .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 16px 28px;
  }
  footer nav {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 26px;
  }
  footer nav a {
    font-weight: 700;
    font-size: 12.5px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    transition: opacity 0.15s;
  }
  footer nav a:hover {
    opacity: 0.7;
  }
  footer p {
    margin: 0;
    text-align: center;
    font-size: 11.5px;
  }
  .legal-links { display: flex; flex-wrap: wrap; justify-content: center; gap: 12px 24px; color: var(--muted); }
  .dropping {
    position: fixed;
    inset: 0;
    z-index: 95;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgba(0, 0, 0, 0.72);
    animation: fade 0.15s ease-out;
  }
  .dropping div {
    display: grid;
    justify-items: center;
    gap: 10px;
    padding: 40px 48px;
    border: 2px dashed rgba(255, 255, 255, 0.6);
    border-radius: 24px;
    text-align: center;
  }
  .dropping b {
    font-size: 22px;
  }
  .dropping span {
    color: var(--muted);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  main { animation: service-entry .35s ease-out both; }
  @keyframes service-entry { from { opacity: 0; transform: translateY(6px); } to { opacity: 1; transform: none; } }
  @media (prefers-reduced-motion: reduce) { main { animation: none; } }
  .boot {
    min-height: 100dvh;
    display: grid;
    place-items: center;
    animation: pulse 1.6s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.5;
    }
  }
  .down {
    position: fixed;
    z-index: 100;
    left: 50%;
    bottom: calc(20px + var(--tabbar));
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: calc(100vw - 32px);
    padding: 10px 16px;
    border-radius: 999px;
    background: rgba(20, 20, 22, 0.95);
    border: 1px solid var(--line);
    box-shadow: 0 16px 40px -10px rgba(0, 0, 0, 0.7);
    font-size: 13px;
  }
</style>
