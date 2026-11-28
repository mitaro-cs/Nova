//! «Монтажный стол» (28.11, выбор владельца): день Nova таймлайном - у каждого зрителя дорожка с клипами просмотров,
//! дорожка нагрузки компьютера и дорожка событий (регистрации, просьбы, неудачные входы, копии базы, ошибки, новые фильмы).
//! Клипы пишет `log_watch` при каждом сохранении места (своё видео и по ссылке): перерыв больше 5 минут - новый клип.

use std::{collections::HashMap, sync::Arc};

use axum::{
    Json,
    extract::{Query, State},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use super::social::{PERSON_COLS, Person, person};
use crate::{App, auth::Manager, error::ApiResult, util::now_ms};

const DAY: i64 = 86_400_000;
/// Перерыв, после которого просмотр - новый клип: пауза на кофе - тот же клип, вернулись через час - новый.
const GAP: i64 = 5 * 60_000;

/// Отметить, что профиль смотрит файл или ссылку сейчас: продлить последний клип или начать новый.
pub fn log_watch(c: &Connection, profile: i64, file: Option<i64>, link: Option<i64>, now: i64) -> rusqlite::Result<()> {
    let n = c.execute(
        "UPDATE watch_log SET ended_at = ?4 WHERE id = (SELECT id FROM watch_log
           WHERE profile_id = ?1 AND file_id IS ?2 AND link_id IS ?3 AND ended_at >= ?4 - ?5 ORDER BY id DESC LIMIT 1)",
        params![profile, file, link, now, GAP],
    )?;
    if n == 0 {
        c.execute(
            "INSERT INTO watch_log (profile_id, file_id, link_id, started_at, ended_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![profile, file, link, now],
        )?;
    }
    Ok(())
}

/// Раз в 5 минут - загрузка процессора (где её умеем мерить, сейчас Windows); хранится 8 дней.
pub async fn sample_load(app: Arc<App>) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        let cpu = crate::monitor::snapshot(&app.data)["cpu"].as_f64();
        let now = now_ms();
        let _ = app.db.with(|c| {
            if let Some(cpu) = cpu {
                c.execute("INSERT OR REPLACE INTO load_log (at, cpu) VALUES (?, ?)", params![now, cpu])?;
            }
            c.execute("DELETE FROM load_log WHERE at < ?", [now - 8 * DAY])?;
            c.execute("DELETE FROM watch_log WHERE ended_at < ?", [now - 400 * DAY])
        });
    }
}

#[derive(Deserialize)]
pub struct DayQuery {
    /// День «ГГГГ-ММ-ДД» по часам зрителя; нет - сегодня.
    date: Option<String>,
    /// Смещение часового пояса в минутах, восток - плюс.
    tz: Option<i64>,
}

/// Дней от 1970-01-01 до даты (григорианский календарь).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Начало дня (мс Unix) по дате и часовому поясу.
pub fn day_start(date: Option<&str>, tz_min: i64, now: i64) -> i64 {
    let shift = tz_min * 60_000;
    let parsed = date.and_then(|s| {
        let mut it = s.splitn(3, '-').map(|x| x.parse::<i64>().ok());
        let (y, m, d) = (it.next()??, it.next()??, it.next()??);
        ((1..=12).contains(&m) && (1..=31).contains(&d) && (2000..=2200).contains(&y)).then(|| days_from_civil(y, m, d))
    });
    let days = parsed.unwrap_or_else(|| (now + shift).div_euclid(DAY));
    days * DAY - shift
}

struct Film {
    title: String,
    label: Option<String>,
    backdrop: Option<String>,
    poster: Option<String>,
    href: Option<String>,
}

fn film_of_file(c: &Connection, id: i64) -> rusqlite::Result<Option<Film>> {
    c.query_row(
        "SELECT t.id, t.title, f.season, f.episode, COALESCE(t.backdrop_sm, t.backdrop_md, t.backdrop), COALESCE(t.poster_sm, t.poster)
         FROM files f JOIN titles t ON t.id = f.title_id WHERE f.id = ?",
        [id],
        |r| {
            Ok(Film {
                title: r.get(1)?,
                label: Some(super::catalog::episode_label(r.get(2)?, r.get(3)?, None)).filter(|l| !l.is_empty()),
                backdrop: super::img(r.get(4)?),
                poster: super::img(r.get(5)?),
                href: Some(format!("/title/{}", r.get::<_, i64>(0)?)),
            })
        },
    )
    .optional()
}

fn film_of_link(app: &App, id: i64) -> ApiResult<Option<Film>> {
    // Без вложенной блокировки базы: `display_title` сам берёт соединение.
    let row = app.db.with(|c| {
        c
        .query_row(
            "SELECT l.label, l.season, l.episode, COALESCE(e.backdrop, t.backdrop_sm, t.backdrop), COALESCE(NULLIF(e.poster, ''), t.poster_sm, t.poster),
                    CASE WHEN e.id IS NOT NULL THEN '/ext/' || e.id WHEN t.id IS NOT NULL THEN '/title/' || t.id ELSE '/watch/link/' || l.id END
             FROM links l LEFT JOIN ext_titles e ON e.id = l.ext_id LEFT JOIN titles t ON t.id = l.title_id WHERE l.id = ?",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<i32>>(1)?,
                    r.get::<_, Option<i32>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .optional()
    })?;
    Ok(row.map(|(label, s, e, backdrop, poster, href)| Film {
        // Название без сезона - сезон и серия отдельно.
        title: super::links::display_title(app, id)
            .map(|t| t.split(" - ").next().unwrap_or(&t).to_string())
            .unwrap_or_else(|| super::links::tidy_label(&label)),
        label: Some(super::catalog::episode_label(s, e, None)).filter(|l| !l.is_empty()),
        backdrop: super::img(backdrop),
        poster: super::img(poster),
        href: Some(href),
    }))
}

/// День для монтажного стола: зрители с клипами, нагрузка, события.
pub async fn day(State(app): State<Arc<App>>, _m: Manager, Query(q): Query<DayQuery>) -> ApiResult<Json<Value>> {
    let now = now_ms();
    let tz = q.tz.unwrap_or(0).clamp(-840, 840);
    let from = day_start(q.date.as_deref(), tz, now);
    let to = from + DAY;
    type Clip = (i64, Option<i64>, Option<i64>, i64, i64);
    let rows: Vec<Clip> = app.db.with(|c| {
        let mut st = c.prepare(
            "SELECT profile_id, file_id, link_id, started_at, ended_at FROM watch_log
             WHERE ended_at >= ?1 AND started_at < ?2 ORDER BY started_at",
        )?;
        let r = st.query_map([from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        r.collect()
    })?;
    let mut films: HashMap<(Option<i64>, Option<i64>), Option<Film>> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    let mut clips: HashMap<i64, Vec<Value>> = HashMap::new();
    for (profile, file, link, start, end) in rows {
        let key = (file, link);
        if let std::collections::hash_map::Entry::Vacant(slot) = films.entry(key) {
            let f = match (file, link) {
                (Some(f), _) => app.db.with(|c| film_of_file(c, f))?,
                (_, Some(l)) => film_of_link(&app, l)?,
                _ => None,
            };
            slot.insert(f);
        }
        let Some(Some(f)) = films.get(&key) else { continue };
        if !clips.contains_key(&profile) {
            order.push(profile);
        }
        // Клип в одну точку (одно сохранение) рисуем минутой, иначе его не видно.
        clips.entry(profile).or_default().push(json!({
            "from": start.max(from), "to": end.min(to).max(start.max(from) + 60_000),
            "title": f.title, "label": f.label, "backdrop": f.backdrop, "poster": f.poster, "href": f.href,
        }));
    }
    let mut viewers = Vec::new();
    for id in order {
        let p: Option<Person> = app.db.with(|c| {
            c.query_row(&format!("SELECT {PERSON_COLS} FROM profiles p WHERE p.id = ?"), [id], |r| person(r, 0))
                .optional()
        })?;
        if let Some(p) = p {
            viewers.push(json!({"person": p, "clips": clips.remove(&id).unwrap_or_default()}));
        }
    }
    let load: Vec<(i64, f64)> = app.db.with(|c| {
        let mut st = c.prepare("SELECT at, cpu FROM load_log WHERE at >= ?1 AND at < ?2 ORDER BY at")?;
        let r = st.query_map([from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        r.collect()
    })?;
    Ok(Json(json!({
        "from": from, "to": to, "now": now,
        "viewers": viewers,
        "load": load.into_iter().map(|(at, cpu)| json!([at, cpu])).collect::<Vec<_>>(),
        "events": events(&app, from, to)?,
    })))
}

fn ev(at: i64, kind: &str, text: String, href: Option<&str>, level: &str) -> Value {
    json!({"at": at, "kind": kind, "text": text, "href": href, "level": level})
}

/// События дня: всё, что происходило не в плеере.
fn events(app: &App, from: i64, to: i64) -> ApiResult<Vec<Value>> {
    let mut out: Vec<Value> = app.db.with(|c| {
        let mut out = Vec::new();
        let mut st = c.prepare(
            "SELECT created_at, name FROM users WHERE role != 'host' AND created_at >= ?1 AND created_at < ?2",
        )?;
        for r in st.query_map([from, to], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (at, name) = r?;
            out.push(ev(at, "signup", format!("Новый зритель: {name}"), Some("?tab=settings&page=people"), "info"));
        }
        let mut st = c.prepare(
            "SELECT w.at, p.name, COALESCE((SELECT title FROM title_localizations l WHERE l.id = e.id), e.title)
             FROM wishes w JOIN profiles p ON p.id = w.profile_id JOIN ext_titles e ON e.id = w.ext_id
             WHERE w.at >= ?1 AND w.at < ?2",
        )?;
        for r in
            st.query_map([from, to], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        {
            let (at, name, title) = r?;
            out.push(ev(at, "wish", format!("{name} просит «{title}»"), Some("?tab=settings&page=wishes"), "warn"));
        }
        let mut st =
            c.prepare("SELECT at, login FROM logins WHERE ok = 0 AND at >= ?1 AND at < ?2 ORDER BY at DESC LIMIT 30")?;
        for r in st.query_map([from, to], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (at, login) = r?;
            out.push(ev(
                at,
                "login",
                format!("Неверный пароль у «{login}»"),
                Some("?tab=settings&page=logins"),
                "info",
            ));
        }
        let mut st = c.prepare(
            "SELECT MIN(f.added_at), t.title, t.id FROM files f JOIN titles t ON t.id = f.title_id
             WHERE f.added_at >= ?1 AND f.added_at < ?2 GROUP BY t.id ORDER BY 1 LIMIT 40",
        )?;
        for r in st.query_map([from, to], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
            let (at, title, id) = r?;
            out.push(ev(at, "added", format!("Добавлен «{title}»"), Some(&format!("/title/{id}")), "info"));
        }
        Ok::<_, rusqlite::Error>(out)
    })?;
    if let Ok(dir) = std::fs::read_dir(app.data.join("backups")) {
        for e in dir.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "db")) {
            let at = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64);
            if let Some(at) = at.filter(|a| (from..to).contains(a)) {
                out.push(ev(at, "backup", "Копия базы сделана".into(), Some("?tab=settings&page=upkeep"), "info"));
            }
        }
    }
    for l in crate::logs::recent(30) {
        if l.level == "ERROR" && (from..to).contains(&l.at) {
            out.push(ev(l.at, "error", l.message, Some("?tab=settings&page=stats"), "bad"));
        }
    }
    out.sort_by_key(|e| e["at"].as_i64().unwrap_or(0));
    Ok(out)
}

#[derive(Deserialize)]
pub struct WhoQuery {
    q: String,
}

/// «Кто смотрел …» для «Разговора»: до трёх фильмов по названию и кто их смотрел (своё видео, ссылки, отметки).
pub async fn watched_by(State(app): State<Arc<App>>, _m: Manager, Query(q): Query<WhoQuery>) -> ApiResult<Json<Value>> {
    let needle = q.q.trim().to_lowercase().replace('ё', "е");
    if needle.chars().count() < 2 {
        return Ok(Json(json!([])));
    }
    let low = |s: &str| s.to_lowercase().replace('ё', "е");
    let out = app.db.with(|c| {
        let mut st = c.prepare("SELECT id, title, COALESCE(original_title, ''), COALESCE(poster_sm, poster) FROM titles WHERE hidden = 0")?;
        let own: Vec<(i64, String, String, Option<String>)> =
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        let mut st = c.prepare(
            "SELECT e.id, COALESCE((SELECT title FROM title_localizations l WHERE l.id = e.id), e.title), e.title, NULLIF(e.poster, '')
             FROM ext_titles e WHERE e.id IN (SELECT ext_id FROM links WHERE ext_id IS NOT NULL
                                             UNION SELECT ext_id FROM ext_marks WHERE status IN ('watched', 'watching'))",
        )?;
        let ext: Vec<(String, String, String, Option<String>)> =
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        for (id, title, original, poster) in own.into_iter().filter(|t| low(&t.1).contains(&needle) || low(&t.2).contains(&needle)) {
            let mut st = c.prepare(&format!(
                "SELECT {PERSON_COLS} FROM profiles p WHERE p.id IN (
                   SELECT pr.profile_id FROM progress pr JOIN files f ON f.id = pr.file_id WHERE f.title_id = ?1
                   UNION SELECT lp.profile_id FROM link_progress lp JOIN links l ON l.id = lp.link_id WHERE l.title_id = ?1
                   UNION SELECT profile_id FROM watched WHERE title_id = ?1)"
            ))?;
            let people: Vec<Person> = st.query_map([id], |r| person(r, 0))?.collect::<Result<_, _>>()?;
            let _ = original;
            out.push(json!({"title": title, "poster": super::img(poster), "href": format!("/title/{id}"), "people": people}));
        }
        for (id, title, original, poster) in ext.into_iter().filter(|t| low(&t.1).contains(&needle) || low(&t.2).contains(&needle)) {
            let mut st = c.prepare(&format!(
                "SELECT {PERSON_COLS} FROM profiles p WHERE p.id IN (
                   SELECT lp.profile_id FROM link_progress lp JOIN links l ON l.id = lp.link_id WHERE l.ext_id = ?1
                   UNION SELECT profile_id FROM ext_marks WHERE ext_id = ?1 AND status IN ('watched', 'watching'))"
            ))?;
            let people: Vec<Person> = st.query_map([&id], |r| person(r, 0))?.collect::<Result<_, _>>()?;
            let _ = original;
            out.push(json!({"title": title, "poster": super::img(poster), "href": format!("/ext/{id}"), "people": people}));
        }
        Ok::<_, rusqlite::Error>(out)
    })?;
    Ok(Json(Value::Array(out.into_iter().take(3).collect())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_start_uses_local_midnight() {
        // 2026-11-28 по Москве (UTC+3) начинается 27-го в 21:00 UTC.
        let start = day_start(Some("2026-11-28"), 180, 0);
        assert_eq!(start, days_from_civil(2026, 11, 28) * DAY - 3 * 3_600_000);
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        // Без даты - сегодня по часам зрителя: 23:30 UTC 27-го - это уже 28-е в Москве.
        let now = days_from_civil(2026, 11, 27) * DAY + 23 * 3_600_000 + 30 * 60_000;
        assert_eq!(day_start(None, 180, now), start);
        // Мусор вместо даты - сегодня.
        assert_eq!(day_start(Some("вчера"), 180, now), start);
    }

    #[test]
    fn log_watch_extends_and_splits_clips() {
        let db = crate::db::Db::memory().unwrap();
        db.with(|c| {
            c.execute("INSERT INTO users (id, login, name, role, created_at) VALUES (1, 'a', 'А', 'viewer', 0)", [])?;
            c.execute("INSERT INTO profiles (id, user_id, name, created_at) VALUES (1, 1, 'А', 0)", [])?;
            log_watch(c, 1, None, None, 1_000_000)?;
            log_watch(c, 1, None, None, 1_060_000)?;
            // Через час - новый клип.
            log_watch(c, 1, None, None, 1_060_000 + 3_600_000)?;
            let n: i64 = c.query_row("SELECT COUNT(*) FROM watch_log", [], |r| r.get(0))?;
            let end: i64 = c.query_row("SELECT ended_at FROM watch_log ORDER BY id LIMIT 1", [], |r| r.get(0))?;
            assert_eq!((n, end), (2, 1_060_000));
            Ok::<_, rusqlite::Error>(())
        })
        .unwrap();
    }
}
