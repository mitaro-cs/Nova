import { expect, test } from './util-test';
import { expectClean, url } from './util';

// «Управление» (28.11): монтажный стол - главное, разговор с Nova - отдельно, настройки - списком, как в телефоне.
test('монтажный стол: день, дорожки, белая линия, дела', async ({ page }) => {
  await page.goto(url('/admin'));
  const views = page.getByRole('navigation', { name: 'Разделы управления' });
  await expect(views.getByRole('link', { name: 'Монтажный стол' })).toHaveAttribute('aria-current', 'page');
  const desk = page.getByRole('region', { name: 'Монтажный стол' });
  await expect(desk.getByRole('heading', { name: /Сегодня/ })).toBeVisible();
  const line = desk.getByRole('slider', { name: 'Время дня' });
  await expect(line).toBeVisible();
  // Стрелкой назад - на 5 минут раньше, монитор показывает это время.
  const before = Number(await line.getAttribute('aria-valuenow'));
  await line.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(line).toHaveAttribute('aria-valuenow', String(Math.max(0, before - 5)));
  await expect(desk.getByRole('heading', { name: /Дела/ })).toBeVisible();
  // Вчера - и назад.
  await desk.getByRole('button', { name: 'Предыдущий день' }).click();
  await expect(desk.getByRole('heading', { name: /Вчера/ })).toBeVisible();
  await desk.getByRole('button', { name: 'Следующий день' }).click();
  await expect(desk.getByRole('heading', { name: /Сегодня/ })).toBeVisible();
  await expectClean(page, 'монтажный стол');
});

test('разговор: Nova понимает простые фразы', async ({ page }) => {
  await page.goto(url('/admin?tab=talk'));
  const talk = page.getByRole('region', { name: 'Разговор с Nova' });
  await talk.getByRole('button', { name: 'Очистить переписку' }).click();
  await talk.getByLabel('Сообщение Nova').fill('как дела у сервера?');
  await talk.getByRole('button', { name: 'Отправить' }).click();
  await expect(talk.getByRole('log')).toContainText(/Nova .* работает/);
  await talk.getByLabel('Сообщение Nova').fill('где настроить почту');
  await page.keyboard.press('Enter');
  await talk.getByRole('link', { name: /Безопасность и почта/ }).last().click();
  await expect(page).toHaveURL(/tab=settings&page=security/);
  await expect(page.getByRole('heading', { name: 'Безопасность и почта', level: 2 })).toBeVisible();
});

test('настройки: список пунктов, страница пункта, прежние адреса', async ({ page }) => {
  await page.goto(url('/admin?tab=settings&page=signup'));
  await expect(page.getByRole('heading', { name: 'Регистрация и места', level: 2 })).toBeVisible();
  await expect(page.getByLabel('Мест в бете')).toHaveValue('100');
  await expectClean(page, 'настройки: регистрация');
  // Прежний адрес «Папки» - пункт «Фильмы и папки».
  await page.goto(url('/admin?tab=folders'));
  await expect(page.getByRole('heading', { name: 'Фильмы и папки', level: 2 })).toBeVisible();
  // Зрители - окно человека.
  await page.goto(url('/admin?tab=settings&page=people'));
  const cards = page.getByRole('list', { name: 'Зрители' });
  await cards.getByRole('button', { name: /Анна/ }).click();
  const dlg = page.getByRole('dialog', { name: /Анна/ });
  await expect(dlg.getByText('Может скачивать')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  // Поиск по управлению.
  await page.keyboard.press('Control+k');
  const pal = page.getByRole('dialog', { name: 'Найти в управлении' });
  await pal.getByLabel('Что найти').fill('ночной');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/tab=settings&page=player/);
  await expect(page.getByRole('heading', { name: 'Плеер и перекодирование', level: 2 })).toBeVisible();
});
