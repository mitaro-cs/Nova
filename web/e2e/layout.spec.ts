import { test } from './util-test';
import { env, expectClean, url } from './util';

// Каждая страница на телефоне, планшете и компьютере: без наложений и горизонтальной прокрутки.

const PAGES = [
  ['/', 'главная'],
  ['/?tab=movies', 'фильмы'],
  ['/?tab=series', 'сериалы'],
  ['/?tab=anime', 'аниме'],
  ['/?tab=movies&status=want', 'хочу посмотреть'],
  ['/?tab=movies&status=watching', 'смотрю'],
  ['/?tab=movies&status=watched', 'просмотрено'],
  ['/search?q=на', 'поиск'],
  ['/profile', 'аккаунт'],
  ['/my', 'подборки'],
  ['/discover', 'обзор'],
  ['/feed', 'что смотреть'],
  ['/my?m=watched', 'подборки: просмотрено'],
  ['/discover?chart=top_movies', 'топ-250'],
  ['/discover?kind=series', 'обзор: сериалы'],
  ['/ext/tt1196946', 'фильм из IMDb'],
  ['/admin', 'управление: монтажный стол'],
  ['/admin?tab=talk', 'управление: разговор'],
  ['/admin?tab=settings', 'управление: настройки'],
  ['/admin?tab=setup', 'мастер настройки'],
  ['/admin?tab=settings&page=folders', 'папки'],
  ['/admin?tab=settings&page=catalog', 'каталог'],
  ['/admin?tab=settings&page=wishes', 'просьбы'],
  ['/admin?tab=settings&page=showcase', 'тема недели'],
  ['/admin?tab=settings&page=people', 'зрители'],
  ['/admin?tab=settings&page=signup', 'регистрация'],
  ['/admin?tab=settings&page=logins', 'журнал входов'],
  ['/admin?tab=settings&page=video', 'видео по ссылке'],
  ['/admin?tab=settings&page=meta', 'описания'],
  ['/admin?tab=settings&page=player', 'плеер и ffmpeg'],
  ['/admin?tab=settings&page=net', 'доступ'],
  ['/admin?tab=settings&page=security', 'безопасность'],
  ['/admin?tab=settings&page=upkeep', 'обслуживание'],
  ['/admin?tab=settings&page=stats', 'статистика'],
  ['/admin?tab=settings&page=update', 'обновление'],
  ['/legal/privacy', 'политика конфиденциальности'],
] as const;

for (const [path, what] of PAGES) {
  test(`вёрстка: ${what}`, async ({ page }) => {
    await page.goto(url(path));
    await expectClean(page, what);
  });
}

test('вёрстка: страница фильма и сериала', async ({ page }) => {
  for (const t of ['Ла-Ла Ленд', 'Очень длинное название фильма, чтобы проверить переносы строк на узком телефоне', 'Тьма']) {
    await page.goto(url(`/title/${env().ids[t]}`));
    await expectClean(page, t);
  }
});

test('вёрстка: люди, страница человека, чаты', async ({ page }) => {
  const { people } = env();
  for (const [path, what] of [
    ['/people', 'люди'],
    [`/people/${people.anna}`, 'страница Анны'],
    [`/people/${people.me}`, 'своя страница'],
    ['/chats', 'чаты'],
    [`/chats/${people.anna}`, 'переписка'],
  ]) {
    await page.goto(url(path));
    await expectClean(page, what);
  }
});

test('вёрстка: вход (без сессии)', async ({ browser }) => {
  const ctx = await browser.newContext({ storageState: { cookies: [], origins: [] } });
  const page = await ctx.newPage();
  await page.goto(env().publicURL + '/login');
  await expectClean(page, 'вход');
  await ctx.close();
});

// Другие экраны: маленький телефон, телефон боком, ноутбук, Full HD и 2K (на компьютерном проекте -
// размеры задаём сами).
test('вёрстка: любые размеры экрана', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'размеры задаёт сам тест');
  test.setTimeout(480_000);
  const sizes = [
    [320, 640],
    [360, 780],
    [430, 932],
    [844, 390],
    [1024, 700],
    [1920, 1080],
    [2560, 1440],
  ];
  // Узкие телефоны (320, 360) и большие (430): нижняя панель из шести разделов, капсулы профиля, серии.
  const { people } = env();
  const paths = ['/', '/?tab=series', '/discover', '/search?q=на', '/my', '/profile', '/profile?tab=account', `/people/${people.me}`, `/chats/${people.anna}`, '/ext/tt1196946', `/title/${env().ids['Тьма']}`, `/title/${env().ids['Ла-Ла Ленд']}`];
  for (const [width, height] of sizes) {
    await page.setViewportSize({ width, height });
    for (const path of paths) {
      await page.goto(url(path));
      await expectClean(page, `${path} на ${width}×${height}`);
    }
  }
});
