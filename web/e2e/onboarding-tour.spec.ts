import { expect, test } from './util-test';
import { url } from './util';

// Знакомство: любой фильм можно найти поиском. Экскурсия - «Трейлер»: короткий ролик из сцен, никуда не переходит.

const film = { id: 'tt7654321', kind: 'movie', title: 'Тестовый фильм', original: null, year: 2024, rating: 8, poster: null, genres: ['Фантастика'], local: null, mark: null, wished: false };
const found = { ...film, id: 'tt1111111', title: 'Найденный поиском' };

test('знакомство: фильм выбирается через поиск по каталогу', async ({ page }) => {
  await page.addInitScript(() => sessionStorage.setItem('nova-onboarding:1', '1'));
  await page.route(/\/api\/discover(?:\?|$)/, (route) => route.fulfill({ json: { rows: [{ key: 'popular_movies', title: 'Популярное', items: [film] }] } }));
  await page.route('**/api/discover/search?*', (route) => route.fulfill({ json: [found] }));
  const saved: string[] = [];
  await page.route('**/api/me/favorites', (route) => {
    saved.push(route.request().postDataJSON().key);
    return route.fulfill({ json: { favorites: saved } });
  });
  await page.goto(url('/'));
  const guide = page.getByRole('dialog', { name: 'Знакомство с Nova' });
  await expect(guide).toBeVisible();
  await guide.getByRole('button', { name: 'Продолжить' }).click();
  await guide.getByRole('button', { name: 'Продолжить' }).click();
  await guide.getByRole('searchbox', { name: 'Найти фильм' }).fill('найден');
  await guide.getByRole('button', { name: 'Найденный поиском' }).click();
  // Выбранный фильм виден плашкой, его можно убрать.
  await expect(guide.getByRole('button', { name: /Найденный поиском/ }).first()).toBeVisible();
  await guide.getByRole('button', { name: 'Начать смотреть' }).click();
  await expect.poll(() => saved).toContain('x:tt1111111');
  await expect(guide).toHaveCount(0);
});

test('экскурсия «Монтаж»: сцены сменяются сами и по нажатию, никуда не уводит, Esc закрывает', async ({ page }) => {
  await page.goto(url('/search'));
  const tour = page.getByRole('dialog', { name: 'Экскурсия по Nova' });
  // Слушатель события ставится, когда страница запустилась: повторяем, пока экскурсия не откроется.
  await expect(async () => {
    await page.evaluate(() => window.dispatchEvent(new Event('nova-tour')));
    await expect(tour).toBeVisible({ timeout: 600 });
  }).toPass({ timeout: 10000 });
  await expect(tour.getByRole('heading', { name: 'Каждый вечер - новое кино' })).toBeVisible();
  // Сама переходит дальше через 6,5 с.
  await expect(tour.getByRole('heading', { name: 'Скажите, что хочется' })).toBeVisible({ timeout: 8000 });
  await page.keyboard.press('ArrowRight');
  await expect(tour.getByRole('heading', { name: 'Кино с друзьями - даже на расстоянии' })).toBeVisible();
  await tour.getByRole('button', { name: 'Дальше' }).click();
  await expect(tour.getByRole('heading', { name: 'Смеяться в одном месте' })).toBeVisible();
  await tour.getByRole('button', { name: 'Назад' }).click();
  await expect(tour.getByRole('heading', { name: 'Кино с друзьями - даже на расстоянии' })).toBeVisible();
  // Экскурсия ничего не открывает сама.
  await expect(page).toHaveURL(/\/search/);
  await page.keyboard.press('Escape');
  await expect(tour).toHaveCount(0);
});

test('экскурсия «Монтаж»: финал «Начать смотреть» закрывает', async ({ page }) => {
  await page.goto(url('/'));
  const tour = page.getByRole('dialog', { name: 'Экскурсия по Nova' });
  await expect(async () => {
    await page.evaluate(() => window.dispatchEvent(new Event('nova-tour')));
    await expect(tour).toBeVisible({ timeout: 600 });
  }).toPass({ timeout: 10000 });
  for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowRight');
  await expect(tour.getByRole('heading', { name: 'Приятного просмотра' })).toBeVisible();
  await tour.getByRole('button', { name: 'Начать смотреть' }).click();
  await expect(tour).toHaveCount(0);
});

test('знакомство без IMDb: подборка из своих фильмов, свой фильм находится поиском', async ({ page }) => {
  await page.addInitScript(() => sessionStorage.setItem('nova-onboarding:1', '1'));
  await page.route(/\/api\/discover(?:\?|$)/, (route) => route.fulfill({ json: { rows: [] } }));
  await page.route('**/api/discover/search?*', (route) => route.fulfill({ status: 502, json: { error: 'offline', message: 'Нет интернета' } }));
  const saved: string[] = [];
  await page.route('**/api/me/favorites', (route) => {
    saved.push(route.request().postDataJSON().key);
    return route.fulfill({ json: { favorites: saved } });
  });
  await page.goto(url('/'));
  const guide = page.getByRole('dialog', { name: 'Знакомство с Nova' });
  await expect(guide).toBeVisible();
  await guide.getByRole('button', { name: 'Продолжить' }).click();
  await guide.getByRole('button', { name: 'Продолжить' }).click();
  await expect(guide.locator('.films button').first()).toBeVisible();
  await guide.getByRole('searchbox', { name: 'Найти фильм' }).fill('интерст');
  await guide.getByRole('button', { name: 'Интерстеллар' }).click();
  await guide.getByRole('button', { name: 'Начать смотреть' }).click();
  // номер своего фильма зависит от демо-данных (с видео в CI он другой)
  await expect.poll(() => saved.some((k) => /^t:\d+$/.test(k))).toBe(true);
  await expect(guide).toHaveCount(0);
});
