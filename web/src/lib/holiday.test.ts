import { describe, expect, it } from 'vitest';
import { countdown, inSeason, pauseWish } from './holiday.svelte';

describe('новогоднее оформление', () => {
  it('сезон - с 1 декабря по 14 января', () => {
    expect(inSeason(new Date(2026, 10, 30))).toBe(false);
    expect(inSeason(new Date(2026, 11, 1))).toBe(true);
    expect(inSeason(new Date(2027, 0, 14, 23))).toBe(true);
    expect(inSeason(new Date(2027, 0, 15))).toBe(false);
  });
  it('отсчёт по-русски', () => {
    expect(countdown(new Date(2026, 11, 2, 18))).toBe('До Нового года 30 дней');
    expect(countdown(new Date(2026, 11, 10))).toBe('До Нового года 22 дня');
    expect(countdown(new Date(2026, 11, 11))).toBe('До Нового года 21 день');
    expect(countdown(new Date(2026, 11, 30, 23, 59))).toBe('До Нового года 2 дня');
    expect(countdown(new Date(2026, 11, 31, 1))).toBe('Сегодня Новый год');
    expect(countdown(new Date(2027, 0, 3))).toBe('С Новым годом!');
  });
  it('пожелание на паузе', () => {
    expect(pauseWish(new Date(2026, 11, 20))).toBe('С наступающим!');
    expect(pauseWish(new Date(2027, 0, 2))).toBe('С Новым годом!');
  });
});
