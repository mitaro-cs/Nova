import { expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

export const env = (): {
  baseURL: string;
  publicURL: string;
  ids: Record<string, number>;
  people: { me: number; anna: number; boris: number };
} =>
  JSON.parse(readFileSync(join(import.meta.dirname, '.env.json'), 'utf8'));

export const url = (path: string) => env().baseURL + path;

/**
 * Вёрстка без пересечений:
 * - страница не шире экрана (нет горизонтальной прокрутки);
 * - ни одна строка текста не наезжает на другую и на кнопку/поле;
 * - кнопки и поля не наезжают друг на друга;
 * - ничего не вылезает за правый край, кроме лент с прокруткой.
 * Нижняя панель телефона (fixed внизу) с прокручиваемым содержимым не сравнивается.
 */
export async function expectClean(page: Page, what: string) {
  await page.waitForLoadState('networkidle');
  await page.evaluate(() => document.fonts.ready);
  // html и body обрезают лишнее справа (overflow-x: clip - для нижней панели на iPhone): на время
  // замера обрезку снимаем, иначе вылезающее за экран не было бы видно.
  await page.evaluate(() => {
    document.documentElement.style.overflowX = 'visible';
    document.body.style.overflowX = 'visible';
  });
  const problems = await page.evaluate(() => {
    const out: string[] = [];
    const W = document.documentElement.clientWidth;
    // На телефоне и планшете прокручивается body (оболочка), на компьютере - окно.
    const scrollW = Math.max(document.documentElement.scrollWidth, document.body.scrollWidth);
    if (scrollW > W + 1) {
      // Кто распирает: самый глубокий элемент за правым краем без прокручиваемого предка.
      const culprits = [...document.body.querySelectorAll('*')].filter((e) => {
        if (e.getBoundingClientRect().right <= W + 1) return false;
        for (let p = e.parentElement; p && p !== document.body; p = p.parentElement) {
          if (getComputedStyle(p).overflowX !== 'visible') return false;
        }
        return ![...e.children].some((c) => c.getBoundingClientRect().right > W + 1);
      });
      const who = culprits.slice(0, 3).map((e) => `<${e.tagName.toLowerCase()} class="${e.getAttribute('class') ?? ''}">`);
      out.push(`страница шире экрана: ${scrollW} > ${W} (${who.join(', ')})`);
    }

    const visible = (el: Element) => {
      // В закрытом details браузер может сохранить геометрию потомков, хотя они не рисуются.
      const closed = el.closest('details:not([open])');
      if (closed && !closed.querySelector(':scope > summary')?.contains(el)) return false;
      const s = getComputedStyle(el);
      return s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0.05;
    };
    const fixedOf = (el: Element | null): Element | null => {
      for (let e = el; e; e = e.parentElement) {
        const p = getComputedStyle(e).position;
        if (p === 'fixed' || p === 'sticky') return e;
      }
      return null;
    };
    // Обрезка прокручиваемым или overflow:hidden предком - видимая часть.
    // Считая и сам элемент: текст с многоточием обрезан своим же `overflow: hidden`.
    const clip = (el: Element, r: DOMRect) => {
      let { left, top, right, bottom } = r;
      for (let e: Element | null = el; e; e = e.parentElement) {
        const s = getComputedStyle(e);
        if (s.overflowX !== 'visible' || s.overflowY !== 'visible') {
          const c = e.getBoundingClientRect();
          left = Math.max(left, c.left);
          right = Math.min(right, c.right);
          top = Math.max(top, c.top);
          bottom = Math.min(bottom, c.bottom);
        }
      }
      return { left, top, right, bottom };
    };
    // Считая сам элемент: подпись с многоточием обрезана своим же overflow: hidden.
    const scrollsX = (el: Element) => {
      for (let e: Element | null = el; e; e = e.parentElement) {
        const s = getComputedStyle(e).overflowX;
        if (s === 'auto' || s === 'scroll' || s === 'hidden' || s === 'clip') return true;
      }
      return false;
    };
    const name = (el: Element) => {
      const t = (el.textContent ?? '').trim().replace(/\s+/g, ' ').slice(0, 40);
      return `<${el.tagName.toLowerCase()}${el.className && typeof el.className === 'string' ? '.' + el.className.split(' ')[0] : ''}> «${t}»`;
    };

    const turned = new Map<Element, Element | null>();
    const turnedOf = (el: Element | null): Element | null => {
      if (!el || el === document.body) return null;
      const known = turned.get(el);
      if (known !== undefined) return known;
      const t = getComputedStyle(el).transform;
      const m = t && t !== 'none' ? new DOMMatrix(t) : null;
      const v = m && (Math.abs(m.b) > 0.01 || Math.abs(m.c) > 0.01) ? el : turnedOf(el.parentElement);
      turned.set(el, v);
      return v;
    };
    type Box = { el: Element; r: { left: number; top: number; right: number; bottom: number }; kind: 'text' | 'ctl' };
    const boxes: Box[] = [];
    // Строки текста - по прямоугольникам самих текстовых узлов.
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if (!n.textContent?.trim()) continue;
      const el = n.parentElement!;
      if (!visible(el) || el.closest('[aria-hidden="true"], svg, script, style')) continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      for (const r of range.getClientRects()) {
        if (r.width < 1 || r.height < 1) continue;
        const c = clip(el, r);
        if (c.right - c.left < 1 || c.bottom - c.top < 1) continue;
        boxes.push({ el, r: c, kind: 'text' });
        if (r.right > W + 1 && !scrollsX(el)) out.push(`за правым краем: ${name(el)} (${Math.round(r.right)} > ${W})`);
      }
    }
    for (const el of document.querySelectorAll('button, a.btn, a.chip, input, select, textarea, [role="tab"]')) {
      if (!visible(el)) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      const c = clip(el, r);
      if (c.right - c.left < 1 || c.bottom - c.top < 1) continue;
      boxes.push({ el, r: c, kind: 'ctl' });
      if (r.right > W + 1 && !scrollsX(el)) out.push(`за правым краем: ${name(el)}`);
    }
    // Текст не виден: цвет совпадает с фоном (белое на белом - плашки «Хост», «рекомендуем»).
    // Фон - с запоминанием: на «Топ-250» сотни подписей с общими родителями.
    const bgs = new Map<Element, string>();
    const bgOf = (el: Element | null): string => {
      if (!el) return 'rgb(0, 0, 0)';
      const known = bgs.get(el);
      if (known) return known;
      const b = getComputedStyle(el).backgroundColor;
      const v = b && b !== 'rgba(0, 0, 0, 0)' && b !== 'transparent' ? b : bgOf(el.parentElement);
      bgs.set(el, v);
      return v;
    };
    for (const b of boxes) {
      if (b.kind !== 'text') continue;
      if (getComputedStyle(b.el).color === bgOf(b.el)) out.push(`текст не виден (цвет как фон): ${name(b.el)}`);
    }
    const H = innerHeight;
    for (let i = 0; i < boxes.length; i++) {
      for (let j = i + 1; j < boxes.length; j++) {
        const a = boxes[i];
        const b = boxes[j];
        if (a.el === b.el || a.el.contains(b.el) || b.el.contains(a.el)) continue;
        // Строки внутри одного повёрнутого элемента (веер билетов в профиле): прямоугольники по осям у наклонённого
        // текста задевают друг друга, хотя сами строки - нет.
        const ra = turnedOf(a.el);
        if (ra && ra === turnedOf(b.el)) continue;
        const fa = fixedOf(a.el);
        const fb = fixedOf(b.el);
        // Нижние плавающие панели и прокручиваемое содержимое: пересечение зависит от прокрутки.
        if (fa !== fb && ((fa && fa.getBoundingClientRect().top > H / 2) || (fb && fb.getBoundingClientRect().top > H / 2))) continue;
        // Прокрутили вниз: контент идёт под шапку, у неё тогда сплошной фон - так задумано.
        if (fa !== fb && scrollY > 8 && (fa?.tagName === 'HEADER' || fb?.tagName === 'HEADER')) continue;
        // Всплывающее меню поверх страницы - задумано.
        if ((fa && fa !== fb && getComputedStyle(fa).zIndex > '60') || (fb && fa !== fb && getComputedStyle(fb).zIndex > '60')) continue;
        const w = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
        const h = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
        if (w > 1.5 && h > 1.5) out.push(`пересекаются: ${name(a.el)} и ${name(b.el)} (${Math.round(w)}×${Math.round(h)})`);
      }
    }
    return [...new Set(out)].slice(0, 15);
  });
  await page.evaluate(() => {
    document.documentElement.style.overflowX = '';
    document.body.style.overflowX = '';
  });
  expect(problems, `${what}: вёрстка`).toEqual([]);
}

/** Статусы демо-данных как после setup: тесты не зависят друг от друга. */
export async function resetStatuses() {
  const { baseURL, ids } = env();
  const { request } = await import('@playwright/test');
  const api = await request.newContext({ baseURL, storageState: join(import.meta.dirname, '.state.json'), extraHTTPHeaders: { 'x-fsfy': '1' } });
  const set = async (t: string, list: boolean, watched: boolean) => {
    await api.put(`/api/titles/${ids[t]}/watched`, { data: { value: watched } });
    await api.put(`/api/list/${ids[t]}`, { data: { value: list } });
  };
  await set('Амели', false, false);
  await set('Дюна', true, false);
  await set('Интерстеллар', true, false);
  await set('Ла-Ла Ленд', false, true);
  await set('Паразиты', false, true);
  await api.dispose();
}

/** Новый человек на сайте (заводит хост) и его вход - для сценариев, которые меняют дружбу. */
export async function stranger(name: string) {
  const { baseURL, publicURL } = env();
  const { request } = await import('@playwright/test');
  const host = await request.newContext({ baseURL, storageState: join(import.meta.dirname, '.state.json'), extraHTTPHeaders: { 'x-fsfy': '1' } });
  const login = `u${Date.now().toString(36)}${Math.floor(Math.random() * 1e4)}`;
  // Имя занято (проекты phone/tablet/desktop идут подряд на одних данных) - то же имя с номером.
  let r = await host.post('/api/admin/users', { data: { name, login, password: 'пароль-12345' } });
  for (let n = 2; r.status() === 409 && (await r.text()).includes('name_taken') && n < 9; n++)
    r = await host.post('/api/admin/users', { data: { name: `${name} ${n}`, login, password: 'пароль-12345' } });
  if (!r.ok()) throw new Error(`новый человек: ${r.status()} ${await r.text()}`);
  await host.dispose();
  const c = await request.newContext({ baseURL: publicURL, extraHTTPHeaders: { 'x-fsfy': '1' } });
  await c.post('/api/auth/login', { data: { login, password: 'пароль-12345' } });
  await c.post('/api/me/consent', { data: { version: 1 } });
  const id = (await (await c.get('/api/me')).json()).user.profile.id as number;
  return { c, id };
}

/** Телефон: на странице фильма - постер как у Disney+, действия - в окне «…», на главной - выбор раздела. */
export const narrow = (page: Page) => (page.viewportSize()?.width ?? 0) <= 640;
/** Компьютер: верх страницы фильма по макету Rewind (`RewindHero`), от 981 px. */
export const wide = (page: Page) => (page.viewportSize()?.width ?? 0) >= 981;

/** Нажать действие фильма: в панели (планшет, компьютер) или в окне «…» (телефон). */
export async function act(page: Page, name: string | RegExp) {
  const exact = typeof name === 'string';
  // Планшет - действия в панели рядом с постером; компьютер (по макету Rewind) и телефон - в окне «…».
  if (!narrow(page) && !wide(page)) return page.getByRole('button', { name, exact }).first().click();
  const sheet = page.getByRole('dialog', { name: /.+/ }).filter({ has: page.getByRole('button', { name, exact }) });
  if (!(await sheet.isVisible().catch(() => false))) await page.getByRole('button', { name: 'Ещё действия' }).click();
  await sheet.getByRole('button', { name, exact }).first().click();
}

/** Выбрать пункт в выпадающем списке интерфейса (`ui/Select.svelte`): открыть по подписи и нажать вариант. */
export async function choose(page: Page, name: string, option: string | RegExp, scope: Pick<Page, 'getByRole'> = page) {
  await scope.getByRole('combobox', { name, exact: true }).click();
  await page.getByRole('option', { name: option, exact: typeof option === 'string' }).click();
}

/** Главная открылась: большой кадр «Рекомендуем» (на любом экране). */
export async function expectHome(page: Page) {
  await expect(page.getByRole('region', { name: 'Рекомендуем' })).toBeVisible();
}

/** Кнопка плеера: на компьютере - в строке управления, на телефоне - пункт меню «Настройки» (26.11: одно меню). */
export async function playerButton(page: Page, name: string, item: string | RegExp = name) {
  const direct = page.getByRole('button', { name, exact: true }).filter({ visible: true });
  if (await direct.count()) return direct.first().click();
  await page.getByRole('button', { name: 'Настройки плеера' }).click();
  await page.getByRole('menuitem', { name: item }).first().click();
}
