import { describe, expect, it } from 'vitest';
import { parse } from './talk';

describe('«Разговор»: понимание простых фраз', () => {
  it('кто смотрит и кто смотрел', () => {
    expect(parse('Кто сейчас смотрит?')).toEqual({ kind: 'watching' });
    expect(parse('кто смотрел «Джокера»')).toEqual({ kind: 'who', q: 'джокера' });
    expect(parse('Кто уже видел Интерстеллар?')).toEqual({ kind: 'who', q: 'интерстеллар' });
  });
  it('регистрация и места', () => {
    expect(parse('закрой регистрацию на выходные')).toEqual({ kind: 'reg', open: false });
    expect(parse('Открой регистрацию')).toEqual({ kind: 'reg', open: true });
    expect(parse('сделай 150 мест')).toEqual({ kind: 'seats', n: 150 });
  });
  it('действия', () => {
    expect(parse('позови Сашу')).toEqual({ kind: 'invite' });
    expect(parse('Обнови Nova')).toEqual({ kind: 'update' });
    expect(parse('сделай копию базы')).toEqual({ kind: 'backup' });
    expect(parse('очисти кэш')).toEqual({ kind: 'cache' });
    expect(parse('добавь фильмы')).toEqual({ kind: 'add' });
    expect(parse('как дела у сервера')).toEqual({ kind: 'server' });
    expect(parse('что нового?')).toEqual({ kind: 'todo' });
  });
  it('настройки по словам', () => {
    expect(parse('где настроить почту')).toEqual({ kind: 'settings', page: 'security' });
    expect(parse('ключ TMDB')).toEqual({ kind: 'settings', page: 'meta' });
    expect(parse('покажи настройки')).toEqual({ kind: 'settings', page: null });
  });
  it('непонятное - подсказка', () => {
    expect(parse('абракадабра')).toEqual({ kind: 'help' });
    expect(parse('   ')).toEqual({ kind: 'help' });
  });
});
