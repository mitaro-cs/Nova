// Новогоднее оформление «Праздник» (выбор владельца 02.12.2026): гирлянда над шапкой, отсчёт до Нового года, снег
// над героем главной и на входе, ряд «Новогоднее кино» (тема `newyear` на сервере), значок «Новогодний марафон», надпись
// на паузе, салют в полночь. Знак Nova не меняется (просьба владельца). Сезон - с 1 декабря по 14 января (как
// `themes::new_year_season`); выключатель - «Профиль → Новогоднее оформление» (localStorage `nova-holiday`).
// Выключены анимации (`no-motion`) - снег и огни стоят.

const KEY = 'nova-holiday';

/** Праздничный сезон по местному времени. */
export function inSeason(d = new Date()): boolean {
  const m = d.getMonth();
  return m === 11 || (m === 0 && d.getDate() <= 14);
}

function stored(): boolean {
  try {
    return localStorage.getItem(KEY) !== 'off';
  } catch {
    return true;
  }
}

export const holiday = $state({ wanted: typeof localStorage === 'undefined' ? true : stored(), season: inSeason() });

/** Оформление видно: сезон и не выключено. */
export const holidayOn = () => holiday.season && holiday.wanted;

export function setHoliday(on: boolean) {
  holiday.wanted = on;
  try {
    if (on) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, 'off');
  } catch {
    /* без хранилища - до перезагрузки */
  }
}

/** Надпись капсулы в шапке: «До Нового года 29 дней», 31-го - «Сегодня Новый год», в январе - «С Новым годом!». */
export function countdown(d = new Date()): string {
  if (d.getMonth() === 0) return 'С Новым годом!';
  const next = new Date(d.getFullYear() + 1, 0, 1);
  const today = new Date(d.getFullYear(), d.getMonth(), d.getDate());
  const days = Math.round((next.getTime() - today.getTime()) / 86_400_000);
  if (days <= 1) return 'Сегодня Новый год';
  const n10 = days % 10;
  const n100 = days % 100;
  const word = n10 === 1 && n100 !== 11 ? 'день' : n10 >= 2 && n10 <= 4 && (n100 < 10 || n100 >= 20) ? 'дня' : 'дней';
  return `До Нового года ${days} ${word}`;
}

/** Надпись на паузе плеера. */
export const pauseWish = (d = new Date()) => (d.getMonth() === 0 ? 'С Новым годом!' : 'С наступающим!');
