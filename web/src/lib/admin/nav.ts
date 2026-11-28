import type { IconName } from '$lib/ui/icons';

// «Управление» (28.11, выбор владельца): главное - «Монтажный стол» (день Nova таймлайном), отдельно - «Разговор» с Nova,
// всё остальное - «Настройки» одним списком, как в телефоне. Адрес: `?tab=desk|talk|settings|setup`, у настроек `&page=<пункт>`.
// Прежние адреса (`?tab=folders`, `?tab=viewers&sub=signup`, `?tab=wishes`…) ведут на нужный пункт настроек.
export type View = 'desk' | 'talk' | 'settings' | 'setup';

export interface Page {
  id: string;
  label: string;
  /** Одна фраза: что здесь меняется - простыми словами. */
  hint: string;
  icon: IconName;
  group: string;
}

export const PAGES: Page[] = [
  { id: 'folders', label: 'Фильмы и папки', hint: 'Откуда Nova берёт фильмы: папки на этом компьютере и загрузка файлов', icon: 'folder', group: 'Фильмы' },
  { id: 'catalog', label: 'Все фильмы', hint: 'Названия, описания, постеры и файлы каждого фильма', icon: 'film', group: 'Фильмы' },
  { id: 'wishes', label: 'Просьбы зрителей', hint: 'Какие фильмы зрители просят добавить', icon: 'flag', group: 'Фильмы' },
  { id: 'showcase', label: 'Тема недели', hint: 'Подборка, которая открывает главную страницу', icon: 'sparkle', group: 'Фильмы' },
  { id: 'people', label: 'Зрители', hint: 'Кто смотрит Nova: доступ, роль, пароль, приглашения', icon: 'users', group: 'Люди' },
  { id: 'signup', label: 'Регистрация и места', hint: 'Кто может зарегистрироваться сам и сколько мест в бете', icon: 'user', group: 'Люди' },
  { id: 'logins', label: 'Журнал входов', hint: 'Кто и когда входил, неверные пароли', icon: 'eye', group: 'Люди' },
  { id: 'video', label: 'Видео по ссылке', hint: 'Сайты, с которых Nova берёт видео, и их состояние', icon: 'link', group: 'Видео' },
  { id: 'meta', label: 'Описания и постеры', hint: 'Откуда берутся описания, рейтинги, актёры и картинки', icon: 'image', group: 'Видео' },
  { id: 'player', label: 'Плеер и перекодирование', hint: 'ffmpeg и ночной режим - чтобы видео играло и компьютер не шумел', icon: 'play', group: 'Видео' },
  { id: 'net', label: 'Доступ из интернета', hint: 'Адрес, по которому зрители заходят не из дома', icon: 'globe', group: 'Сервер' },
  { id: 'security', label: 'Безопасность и почта', hint: 'Управление с телефона, вход в два шага, письма для сброса пароля', icon: 'lock', group: 'Сервер' },
  { id: 'upkeep', label: 'Обслуживание', hint: 'Нагрузка, копия базы, очистка кэша видео', icon: 'sliders', group: 'Сервер' },
  { id: 'stats', label: 'Статистика', hint: 'Сколько смотрят, что популярно, чем занят диск', icon: 'pulse', group: 'Сервер' },
  { id: 'update', label: 'Обновление', hint: 'Версия Nova и установка новой', icon: 'download', group: 'Сервер' },
];

/** Прежние разделы и вкладки → пункт настроек (или стол). */
const LEGACY: Record<string, string> = {
  // пункты прошлых «Управлений»
  folders: 'folders', catalog: 'catalog', wishes: 'wishes', showcase: 'showcase', people: 'people', signup: 'signup', logins: 'logins',
  video: 'video', meta: 'meta', access: 'net', net: 'net', security: 'security', version: 'update', update: 'update', overview: 'stats',
  stats: 'stats', settings: 'upkeep', server: 'upkeep',
};
const SECTION_DEFAULT: Record<string, string> = { viewers: 'people', library: 'folders', sources: 'video', system: 'upkeep' };

export function resolve(tab: string | null, sub: string | null, page: string | null = null): { view: View; page: string | null } {
  if (tab === 'setup') return { view: 'setup', page: null };
  if (tab === 'talk') return { view: 'talk', page: null };
  if (tab === 'settings') return { view: 'settings', page: PAGES.some((p) => p.id === page) ? page : null };
  if (tab === 'summary' || tab === 'pult' || tab === 'map') {
    return sub === 'stats' ? { view: 'settings', page: 'stats' } : { view: 'desk', page: null };
  }
  if (tab && SECTION_DEFAULT[tab]) return { view: 'settings', page: (sub && LEGACY[sub]) || SECTION_DEFAULT[tab] };
  if (tab && LEGACY[tab]) return { view: 'settings', page: LEGACY[tab] };
  return { view: 'desk', page: null };
}

export const settingsHref = (page?: string) => `?tab=settings${page ? `&page=${page}` : ''}`;
export const VIEWS: { id: View; label: string; icon: IconName }[] = [
  { id: 'desk', label: 'Монтажный стол', icon: 'film' },
  { id: 'talk', label: 'Разговор', icon: 'send' },
  { id: 'settings', label: 'Настройки', icon: 'sliders' },
];
export const viewHref = (v: View) => (v === 'desk' ? '?tab=desk' : `?tab=${v}`);
