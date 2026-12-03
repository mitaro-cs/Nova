//! Nova (внутреннее имя - fsfy, бывший «Films & Serials For You») - домашний кинотеатр: сервер раздаёт фильмы и сериалы с компьютера
//! хоста, интерфейс - в браузере у зрителей и в окне приложения у хоста.

pub mod access;
mod antibot;
pub mod api;
pub mod auth;
pub mod catalog_search;
pub mod cloudpub;
pub mod copy;
pub mod dash_proxy;
pub mod db;
pub mod directors;
pub mod discover;
pub mod episode_locale;
pub mod error;
pub mod franchise;
pub mod hls;
pub mod host;
pub mod images;
pub mod library;
pub mod logs;
mod lordfilm;
pub mod media_meta;
pub mod meta;
pub mod monitor;
pub mod names;
pub mod outbound;
pub mod own_sites;
pub mod release;
pub mod rooms;
pub mod ruwiki;
pub mod site_sources;
pub mod stream;
pub mod taste;
pub mod themes;
pub mod totp;
pub mod tuna;
pub mod util;
pub mod video_health;
pub mod video_search;
mod video_sources;
pub mod web;
pub mod zipstream;

use anyhow::Context;
use axum::Extension;
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinHandle;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const NAME: &str = "Nova";
pub const DEFAULT_PORT: u16 = 17480;
pub const DEFAULT_WINDOW_PORT: u16 = 17481;

pub struct App {
    pub source_sessions: Mutex<HashMap<String, Vec<(String, String)>>>,
    pub site_jobs: Mutex<HashMap<String, tokio::task::JoinHandle<()>>>,
    pub detail_jobs: Mutex<std::collections::HashSet<String>>,
    pub db: db::Db,
    pub data: PathBuf,
    pub images: images::Images,
    pub http: reqwest::Client,
    pub tools: RwLock<library::probe::Tools>,
    pub host: Arc<dyn host::Host>,
    /// (общий порт, порт окна хоста)
    pub ports: (u16, u16),
    pub scan_kick: Notify,
    pub scan_state: Mutex<library::jobs::ScanState>,
    pub meta_kick: Notify,
    pub meta_state: Mutex<meta::MetaState>,
    pub probe_kick: Notify,
    /// Лента IMDb: обновить подборки / докачать постеры.
    pub discover_kick: Notify,
    pub posters_kick: Notify,
    /// Появились фильмы ленты: поискать русские названия.
    pub titles_kick: Notify,
    pub access: access::Access,
    pub login_limit: auth::Limiter,
    pub signup_limit: auth::Limiter,
    /// Общие пределы на весь сайт: регистрации, неверные приглашения, неудачные входы в один аккаунт.
    pub site_limit: auth::Limiter,
    pub account_limit: auth::Limiter,
    /// Сообщений от профиля - не больше 30 в минуту.
    pub message_limit: auth::Limiter,
    pub entries: Mutex<HashMap<String, i64>>,
    /// Как идёт просмотр у зрителей (профиль - последний отчёт плеера) - для «Управления».
    pub playback: Mutex<HashMap<i64, api::play::PlayStat>>,
    /// Замер скорости - не чаще 20 раз в минуту на профиль.
    pub speed_limit: auth::Limiter,
    /// Сообщения об ошибках интерфейса - не больше 20 в минуту на профиль.
    pub diag_limit: auth::Limiter,
    /// Перекодирование нагружает процессор - одновременно немного.
    pub transcode: Arc<Semaphore>,
    pub remux: Arc<Semaphore>,
    pub hls: hls::Hls,
    pub copies: copy::Copies,
    pub inbox: library::inbox::Inbox,
    /// Комнаты совместного просмотра.
    pub rooms: rooms::Rooms,
}

impl App {
    pub fn kick_probe(&self) {
        self.probe_kick.notify_one();
    }

    /// Появился материал: внешний тайтл, файл или ссылка. Сбросить кэш поиска (иначе свежая
    /// находка останется невидимой), сразу разбудить описание, постеры и русские названия.
    pub fn kick_ext(&self) {
        crate::video_search::forget_cache();
        self.meta_kick.notify_one();
        self.posters_kick.notify_one();
        self.titles_kick.notify_one();
    }

    /// Локальный файл или новая ссылка: тот же единый триггер поиска и описания.
    pub fn kick_material(&self) {
        self.kick_ext();
        self.probe_kick.notify_one();
    }

    pub fn reload_tools(&self) {
        let configured = self.db.setting("tools.ffmpeg");
        *self.tools.write() = library::probe::Tools::find(configured.as_deref());
    }

    /// Одноразовая ссылка входа для окна хоста (2 минуты).
    pub fn window_entry(&self) -> String {
        let t = util::token(24);
        let now = util::now_ms();
        let mut e = self.entries.lock();
        e.retain(|_, exp| *exp > now);
        e.insert(t.clone(), now + 120_000);
        format!("http://127.0.0.1:{}/api/host/enter?t={t}", self.ports.1)
    }

    pub fn site_name(&self) -> String {
        self.db.setting_or("site.name", NAME)
    }
}

pub struct Options {
    pub data: PathBuf,
    pub port: Option<u16>,
    pub window_port: Option<u16>,
}

pub fn default_data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("FSFY_DATA") {
        return PathBuf::from(d);
    }
    let home =
        std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/app.fsfy")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or(home).join("app.fsfy")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"))
            .join("app.fsfy")
    }
}

/// Занять порт; занят - соседний, потом любой. Выбранный запоминается: у окна хоста от порта
/// зависят сохранённые настройки браузера.
async fn bind(ip: Ipv4Addr, wanted: u16) -> anyhow::Result<TcpListener> {
    for p in (wanted..wanted.saturating_add(20)).step_by(2) {
        if let Ok(l) = TcpListener::bind((ip, p)).await {
            return Ok(l);
        }
    }
    Ok(TcpListener::bind((ip, 0)).await?)
}

pub struct Running {
    pub app: Arc<App>,
    stop: tokio::sync::watch::Sender<bool>,
    /// Фоновые воркеры: их нужно остановить до резервной копии базы и выхода.
    tasks: Vec<JoinHandle<()>>,
    servers: Vec<JoinHandle<()>>,
}

impl Running {
    pub fn entry_url(&self) -> String {
        self.app.window_entry()
    }

    /// Остановить приём запросов и фоновые задачи, дождаться их окончания.
    ///
    /// Важно для обновления: `desktop::update::backup_db` вызывается после `stop_server`,
    /// поэтому к этому моменту все воркеры должны отпустить соединение с базой.
    pub async fn shutdown(self) {
        let _ = self.stop.send(true);
        for (_, task) in self.app.site_jobs.lock().drain() {
            task.abort();
        }
        self.app.access.shutdown();
        for task in &self.tasks {
            task.abort();
        }
        // Ожидание с тайм-аутом: зависший воркер не должен заблокировать выход или обновление.
        for task in self.tasks {
            let _ = tokio::time::timeout(Duration::from_secs(5), task).await;
        }
        for s in self.servers {
            let _ = tokio::time::timeout(Duration::from_secs(5), s).await;
        }
    }

    pub async fn wait(self) {
        for s in self.servers {
            let _ = s.await;
        }
    }
}

static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// Сколько секунд работает сервер (с первого `start`).
pub fn uptime_secs() -> i64 {
    STARTED.get().map_or(0, |t| t.elapsed().as_secs() as i64)
}

pub async fn start(opts: Options, host: Arc<dyn host::Host>) -> anyhow::Result<Running> {
    STARTED.get_or_init(std::time::Instant::now);
    std::fs::create_dir_all(&opts.data).with_context(|| format!("каталог данных {}", opts.data.display()))?;
    logs::attach(&opts.data);
    let db = db::Db::open(&opts.data.join("fsfy.db"))?;
    let images = images::Images::new(opts.data.join("images"))?;
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (compatible; fsfy/".to_string() + VERSION + ")")
        .build()?;

    let port = opts.port.or_else(|| db.setting("net.port").and_then(|p| p.parse().ok())).unwrap_or(DEFAULT_PORT);
    let wport = opts
        .window_port
        .or_else(|| db.setting("net.window_port").and_then(|p| p.parse().ok()))
        .unwrap_or(DEFAULT_WINDOW_PORT);
    let public = bind(Ipv4Addr::UNSPECIFIED, port).await?;
    let window = bind(Ipv4Addr::LOCALHOST, wport).await?;
    let ports = (public.local_addr()?.port(), window.local_addr()?.port());
    if opts.port.is_none() {
        db.set_setting("net.port", &ports.0.to_string())?;
    }
    if opts.window_port.is_none() {
        db.set_setting("net.window_port", &ports.1.to_string())?;
    }

    let app = Arc::new(App {
        source_sessions: Mutex::default(),
        site_jobs: Mutex::default(),
        detail_jobs: Mutex::default(),
        tools: RwLock::new(library::probe::Tools::find(db.setting("tools.ffmpeg").as_deref())),
        db,
        data: opts.data.clone(),
        images,
        http,
        host,
        ports,
        scan_kick: Notify::new(),
        scan_state: Mutex::default(),
        meta_kick: Notify::new(),
        meta_state: Mutex::default(),
        probe_kick: Notify::new(),
        discover_kick: Notify::new(),
        posters_kick: Notify::new(),
        titles_kick: Notify::new(),
        access: access::Access::default(),
        login_limit: auth::Limiter::new(10, 10 * 60 * 1000),
        signup_limit: auth::Limiter::new(5, 10 * 60 * 1000),
        site_limit: auth::Limiter::new(30, 10 * 60 * 1000),
        account_limit: auth::Limiter::new(50, 10 * 60 * 1000),
        message_limit: auth::Limiter::new(30, 60 * 1000),
        entries: Mutex::default(),
        playback: Mutex::default(),
        speed_limit: auth::Limiter::new(20, 60 * 1000),
        diag_limit: auth::Limiter::new(20, 60 * 1000),
        transcode: Arc::new(Semaphore::new(2)),
        remux: Arc::new(Semaphore::new(8)),
        hls: hls::Hls::default(),
        copies: copy::Copies::default(),
        inbox: library::inbox::Inbox::default(),
        rooms: rooms::Rooms::default(),
    });
    auth::ensure_host(&app)?;
    backfill(&app)?;
    library::inbox::ensure_on_start(&app);

    let mut tasks: Vec<JoinHandle<()>> = Vec::new();
    tasks.push(tokio::spawn(library::jobs::scan_worker(app.clone())));
    // В отладочной сборке brotli 11 медленный (тесты ждали бы секунды) — там сжатие по запросу.
    if !cfg!(debug_assertions) {
        tasks.push(tokio::task::spawn_blocking(web::warm));
    }
    tasks.push(tokio::spawn(library::jobs::probe_worker(app.clone())));
    tasks.push(tokio::spawn(library::inbox::watch_worker(app.clone())));
    tasks.push(tokio::spawn(meta::worker(app.clone())));
    tasks.push(tokio::spawn(cleanup(app.clone())));
    tasks.push(tokio::spawn(hls::janitor(app.clone())));
    tasks.push(tokio::spawn(copy::janitor(app.clone())));
    tasks.push(tokio::spawn(discover::worker(app.clone())));
    tasks.push(tokio::spawn(discover::posters(app.clone())));
    tasks.push(tokio::spawn(discover::images_backfill(app.clone())));
    tasks.push(tokio::spawn(discover::titles_ru(app.clone())));
    tasks.push(tokio::spawn(names::warm_directors(app.clone())));
    tasks.push(tokio::spawn(discover::shrink_posters(app.clone())));
    tasks.push(tokio::spawn(rooms::janitor(app.clone())));
    tasks.push(tokio::spawn(api::sample_load(app.clone())));
    tasks.push(tokio::spawn(api::backfill_link_thumbs(app.clone())));
    tasks.push(tokio::spawn(ruwiki::backfill(app.clone())));
    // Жанры, сохранённые раньше по-английски или описательно (Викиданные), - к общему русскому списку.
    match meta::normalize_stored_genres(&app.db) {
        Ok(n) if n > 0 => tracing::info!("жанры по-русски: {n}"),
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "жанры по-русски"),
    }
    if let Err(e) = meta::drop_unknown_ages(&app.db) {
        tracing::warn!(error = %e, "возрастные метки");
    }
    access::Access::restart(&app);

    let router = api::router(app.clone());
    let (stop, rx) = tokio::sync::watch::channel(false);
    let mut servers = Vec::new();
    for (listener, window) in [(public, false), (window, true)] {
        let r = router.clone().layer(Extension(auth::Via { window }));
        let mut rx = rx.clone();
        servers.push(tokio::spawn(async move {
            let res = axum::serve(listener, r.into_make_service_with_connect_info::<SocketAddr>())
                .with_graceful_shutdown(async move {
                    let _ = rx.wait_for(|s| *s).await;
                })
                .await;
            if let Err(e) = res {
                tracing::error!(error = %e, "сервер остановился");
            }
        }));
    }
    tracing::info!(port = ports.0, window_port = ports.1, "сервер запущен");
    Ok(Running { app, stop, tasks, servers })
}

/// Данные, появившиеся в новой версии, для старых записей.
fn backfill(app: &App) -> rusqlite::Result<()> {
    let ages: Vec<(i64, String)> = app.db.with(|c| {
        let mut st = c.prepare("SELECT id, age FROM titles WHERE age IS NOT NULL AND age_min IS NULL")?;
        let r = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        r.collect()
    })?;
    app.db.tx(|tx| {
        for (id, age) in ages {
            tx.execute("UPDATE titles SET age_min = ? WHERE id = ?", rusqlite::params![taste::age_min(&age), id])?;
        }
        Ok(())
    })
}

/// Раз в час: просроченные сессии и приглашения.
async fn cleanup(app: Arc<App>) {
    loop {
        let now = util::now_ms();
        let _ = app.db.with(|c| {
            c.execute("DELETE FROM sessions WHERE expires_at < ?", [now])?;
            c.execute("DELETE FROM invites WHERE expires_at IS NOT NULL AND expires_at < ?", [now - 7 * 86_400_000])
        });
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}
