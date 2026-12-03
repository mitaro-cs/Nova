//! Доступ к сайту для зрителей:
//! - `lan` - только домашняя сеть (`http://192.168.…:порт`);
//! - `fxtunnel` - бесплатный туннель fxTunnel (`https://имя.fxtun.ru`, работает из России,
//!   белый IP не нужен). Клиент скачивается с GitHub и сверяется по SHA-256;
//! - `cloudpub` - бесплатный российский туннель CloudPub (`https://имя.cloudpub.ru`): связь по
//!   HTTPS на 443, поэтому работает и с VPN, и без; адрес постоянный, выдаёт сервис;
//! - `tuna` - российский туннель tuna.am (`https://<имя>.ru.tuna.am`, один постоянный адрес на аккаунт бесплатно,
//!   вход ключом API; запасной, если CloudPub не открывается из мобильной сети, `tuna.rs`);
//! - `custom` - свой адрес (проброс порта на роутере, свой домен).

use crate::App;
use crate::host::HostEvent;
use crate::util::now_ms;
use parking_lot::Mutex;
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Notify;

pub const FX_API: &str = "https://fxtun.ru";
pub const FX_DOMAIN: &str = "fxtun.ru";
const FX_VERSION: &str = "v3.12.0";
const FX_SHA256: &[(&str, &str)] = &[
    ("darwin-amd64", "3d52e7c4c982ca0ccef29d8022e46f734b0dfc7298661138e5d29f7418b821e2"),
    ("darwin-arm64", "324622e119c0ebb09b8ca1bd3fd1c62e1346c57b4446a323b8ab6d7f8d6bec10"),
    ("linux-amd64", "6708d1ccc43ac2f628dc82e07ede4c0c92bc4fca7b948fdd70bf73c9d6a7dff9"),
    ("linux-arm64", "0afeda5d2e03a7a5ce32408a44a1b8a762609aa7a66a78ee82c5383dbf10cf7a"),
    ("windows-amd64", "b0ba043d6a86271244b430573f3d61d6184ab129d32951126fa77bc6ebf25b2a"),
];
const BACKOFF: &[u64] = &[5, 15, 30, 60, 120];
/// Внутренний знак `run_tuna_once`: узнали постоянный адрес - перезапуск сразу.
const TUNA_GOT_SUB: &str = "\u{0}tuna-sub";

static HTTPS_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"HTTPS:\s*(https://\S+)").unwrap());
static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new("\u{1b}\\[[0-9;?]*[A-Za-z]").unwrap());
static FAILED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)failed to connect:\s*(.*)").unwrap());
static AUTH_ERROR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(unauthori[sz]ed|invalid token|token (is )?(invalid|expired)|401)").unwrap());
static TAKEN_ERROR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(domain|subdomain).*(taken|in use|already|unavailable|reserved)").unwrap());
static LIMIT_ERROR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(limit|too many tunnels)").unwrap());
pub static SUBDOMAIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9](?:[a-z0-9-]{1,30}[a-z0-9])$").unwrap());

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginView {
    pub code: String,
    pub url: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessView {
    pub mode: String,
    /// off, starting, online, retrying, needs_login, error
    pub state: String,
    pub message: Option<String>,
    pub public_url: Option<String>,
    pub lan_url: Option<String>,
    pub subdomain: String,
    pub fx_logged_in: bool,
    pub cp_logged_in: bool,
    /// tuna.am: ключ API сохранён; постоянный адрес аккаунта (имя выдаёт tuna, узнаём из клиента).
    pub tuna_key: bool,
    pub tuna_sub: String,
    pub login: Option<LoginView>,
    pub custom_url: String,
}

#[derive(Default)]
struct Inner {
    state: String,
    message: Option<String>,
    url: Option<String>,
    r#gen: u64,
    login: Option<LoginView>,
}

#[derive(Default)]
pub struct Access {
    inner: Mutex<Inner>,
    stop: Notify,
}

/// Адрес этого компьютера в домашней сети (без отправки пакетов - только выбор маршрута).
pub fn lan_ip() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

pub fn platform() -> Option<String> {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        "windows" => "windows",
        _ => return None,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return None,
    };
    Some(format!("{os}-{arch}"))
}

impl Access {
    pub fn mode(app: &App) -> String {
        app.db.setting_or("access.mode", "lan")
    }

    pub fn view(&self, app: &App) -> AccessView {
        let i = self.inner.lock();
        let mode = Self::mode(app);
        let custom = app.db.setting_or("access.url", "");
        AccessView {
            public_url: match mode.as_str() {
                "custom" if !custom.is_empty() => Some(custom.clone()),
                "fxtunnel" => i.url.clone(),
                "tuna" => i.url.clone().or_else(|| {
                    let saved = app.db.setting_or("access.tuna.url", "");
                    (!saved.is_empty()).then_some(saved)
                }),
                "cloudpub" => i.url.clone().or_else(|| {
                    let saved = app.db.setting_or("access.cp.url", "");
                    (!saved.is_empty()).then_some(saved)
                }),
                _ => None,
            },
            state: match mode.as_str() {
                "lan" => "off".into(),
                "custom" => {
                    if custom.is_empty() {
                        "error".into()
                    } else {
                        "online".into()
                    }
                }
                _ => {
                    if i.state.is_empty() {
                        "starting".into()
                    } else {
                        i.state.clone()
                    }
                }
            },
            message: if matches!(mode.as_str(), "fxtunnel" | "cloudpub" | "tuna") { i.message.clone() } else { None },
            lan_url: lan_ip().map(|ip| format!("http://{ip}:{}", app.ports.0)),
            subdomain: app.db.setting_or("access.fx.sub", ""),
            fx_logged_in: !app.db.setting_or("access.fx.token", "").is_empty(),
            cp_logged_in: crate::cloudpub::CloudPub::new(&app.data).logged_in(),
            tuna_key: !app.db.setting_or("access.tuna.key", "").is_empty(),
            tuna_sub: app.db.setting_or("access.tuna.sub", ""),
            login: i.login.clone().filter(|l| l.expires_at > now_ms()),
            custom_url: custom,
            mode,
        }
    }

    /// Адрес, по которому зрители открывают сайт (для ссылок-приглашений).
    pub fn public_url(&self, app: &App) -> Option<String> {
        let v = self.view(app);
        v.public_url.or(v.lan_url)
    }

    fn set(&self, app: &App, r#gen: u64, state: &str, message: Option<String>, url: Option<Option<String>>) {
        {
            let mut i = self.inner.lock();
            if i.r#gen != r#gen {
                return;
            }
            i.state = state.into();
            i.message = message;
            if let Some(u) = url {
                i.url = u;
            }
        }
        let v = self.view(app);
        app.host.event(HostEvent::Access { url: v.public_url, lan: v.lan_url });
    }

    /// Применить режим из настроек: остановить старое, запустить новое.
    pub fn restart(app: &Arc<App>) {
        let r#gen = {
            let mut i = app.access.inner.lock();
            i.r#gen += 1;
            i.state.clear();
            i.message = None;
            i.url = None;
            i.r#gen
        };
        app.access.stop.notify_waiters();
        let a = app.clone();
        let v = app.access.view(app);
        app.host.event(HostEvent::Access { url: v.public_url, lan: v.lan_url });
        match Self::mode(app).as_str() {
            "fxtunnel" => {
                tokio::spawn(async move { Self::run(a, r#gen).await });
            }
            "cloudpub" => {
                tokio::spawn(async move { Self::run_cp(a, r#gen).await });
            }
            "tuna" => {
                tokio::spawn(async move { Self::run_tuna(a, r#gen).await });
            }
            _ => {}
        }
    }

    fn current(&self, r#gen: u64) -> bool {
        self.inner.lock().r#gen == r#gen
    }

    async fn run(app: Arc<App>, r#gen: u64) {
        let mut failures = 0usize;
        loop {
            let token = app.db.setting_or("access.fx.token", "");
            let sub = app.db.setting_or("access.fx.sub", "");
            if token.is_empty() {
                app.access.set(
                    &app,
                    r#gen,
                    "needs_login",
                    Some("Войдите в fxTunnel - это бесплатно".into()),
                    Some(None),
                );
                return;
            }
            if sub.is_empty() {
                app.access.set(&app, r#gen, "error", Some("Выберите адрес сайта".into()), Some(None));
                return;
            }
            app.access.set(&app, r#gen, "starting", Some("Подключаемся к fxTunnel…".into()), None);
            let err = match Self::run_once(&app, r#gen, &token, &sub).await {
                Ok(e) => e,
                Err(e) => e.to_string(),
            };
            if !app.access.current(r#gen) {
                return;
            }
            if AUTH_ERROR.is_match(&err) {
                let _ = app.db.set_setting("access.fx.token", "");
                app.access.set(
                    &app,
                    r#gen,
                    "needs_login",
                    Some("Вход в fxTunnel устарел - войдите заново".into()),
                    Some(None),
                );
                return;
            }
            let msg = if TAKEN_ERROR.is_match(&err) {
                failures = BACKOFF.len() - 1;
                "Адрес занят другим пользователем fxTunnel. Выберите другой".to_string()
            } else if LIMIT_ERROR.is_match(&err) {
                "С этого аккаунта fxTunnel уже открыт другой туннель. Закройте его - подключимся сами".to_string()
            } else if err.is_empty() {
                "Связь с fxTunnel прервалась - переподключаемся".to_string()
            } else {
                format!("fxTunnel: {err} - переподключаемся")
            };
            app.access.set(&app, r#gen, "retrying", Some(msg), Some(None));
            let delay = BACKOFF[failures.min(BACKOFF.len() - 1)];
            failures += 1;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(delay)) => {}
                _ = app.access.stop.notified() => {}
            }
            if !app.access.current(r#gen) {
                return;
            }
        }
    }

    /// Один запуск клиента; возвращает последнюю ошибку, когда клиент завершился.
    async fn run_once(app: &Arc<App>, r#gen: u64, token: &str, sub: &str) -> anyhow::Result<String> {
        let bin = Self::ensure_client(app, r#gen).await?;
        if !app.access.current(r#gen) {
            return Ok(String::new());
        }
        let pid_file = app.data.join("tools/fxtunnel/run.pid");
        kill_stale(&pid_file, "fxtunnel");
        let mut child = crate::library::probe::command(&bin)
            .args(["http", &app.ports.0.to_string(), "--domain", sub, "--no-inspect"])
            .env("FXTUNNEL_TOKEN", token)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(pid) = child.id() {
            let _ = std::fs::write(&pid_file, pid.to_string());
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
        for out in [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    let _ = tx.send(ANSI.replace_all(&l, "").trim().chars().take(1024).collect()).await;
                }
            });
        }
        drop(tx);
        let mut last_err = String::new();
        let mut online = false;
        let mut warned = false;
        let slow = tokio::time::Instant::now() + Duration::from_secs(45);
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                line = rx.recv() => match line {
                    Some(l) => {
                        if let Some(c) = HTTPS_URL.captures(&l) {
                            online = true;
                            app.access.set(app, r#gen, "online", None, Some(Some(c[1].trim_end_matches('/').to_string())));
                        } else if let Some(c) = FAILED.captures(&l) {
                            last_err = c[1].to_string();
                        } else if l.to_lowercase().contains("error") {
                            last_err = l.chars().take(200).collect();
                        }
                    }
                    None => break,
                },
                _ = app.access.stop.notified() => {}
                _ = tick.tick() => {}
                _ = tokio::time::sleep_until(slow), if !online && !warned => {
                    warned = true;
                    app.access.set(app, r#gen, "starting", Some("fxTunnel отвечает медленно - ждём".into()), None);
                }
            }
            if !app.access.current(r#gen) {
                let _ = child.kill().await;
                let _ = std::fs::remove_file(&pid_file);
                return Ok(String::new());
            }
        }
        let _ = child.wait().await;
        let _ = std::fs::remove_file(&pid_file);
        Ok(last_err)
    }

    async fn ensure_client(app: &Arc<App>, r#gen: u64) -> anyhow::Result<PathBuf> {
        let key = platform().ok_or_else(|| anyhow::anyhow!("для этой системы нет клиента fxTunnel"))?;
        let sha = FX_SHA256
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, s)| *s)
            .ok_or_else(|| anyhow::anyhow!("нет клиента для {key}"))?;
        let dir = app.data.join("tools/fxtunnel");
        let target = dir.join(if cfg!(windows) { "fxtunnel.exe" } else { "fxtunnel" });
        if target.is_file() {
            return Ok(target);
        }
        app.access.set(app, r#gen, "starting", Some("Скачиваем клиент fxTunnel…".into()), None);
        std::fs::create_dir_all(&dir)?;
        let asset = format!("fxtunnel-{key}{}", if cfg!(windows) { ".exe" } else { "" });
        let url = format!("https://github.com/mephistofox/fxtun.dev/releases/download/{FX_VERSION}/{asset}");
        let bytes =
            app.http.get(url).timeout(Duration::from_secs(300)).send().await?.error_for_status()?.bytes().await?;
        if hex::encode(Sha256::digest(&bytes)) != sha {
            anyhow::bail!("скачанный клиент fxTunnel не совпал с ожидаемым - не запускаем");
        }
        let part = dir.join(format!("{asset}.part"));
        std::fs::write(&part, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&part, &target)?;
        Ok(target)
    }

    // ---------- CloudPub ----------

    async fn run_cp(app: Arc<App>, r#gen: u64) {
        let cp = crate::cloudpub::CloudPub::new(&app.data);
        let mut failures = 0usize;
        loop {
            if !cp.logged_in() {
                app.access.set(
                    &app,
                    r#gen,
                    "needs_login",
                    Some("Войдите в CloudPub - это бесплатно".into()),
                    Some(None),
                );
                return;
            }
            let started = tokio::time::Instant::now();
            let err = match Self::run_cp_once(&app, r#gen, &cp).await {
                Ok(e) => e,
                Err(e) => e.to_string(),
            };
            if !app.access.current(r#gen) {
                return;
            }
            if started.elapsed() >= Duration::from_secs(60) {
                failures = 0;
            }
            if crate::cloudpub::AUTH_ERROR.is_match(&err) {
                app.access.set(&app, r#gen, "needs_login", Some("CloudPub просит войти заново".into()), Some(None));
                return;
            }
            let msg = if err.is_empty() {
                "Связь с CloudPub прервалась - переподключаемся".to_string()
            } else {
                format!("CloudPub: {err} - переподключаемся")
            };
            app.access.set(&app, r#gen, "retrying", Some(msg), Some(None));
            let delays = [2, 5, 10, 20, 30];
            let delay = delays[failures.min(delays.len() - 1)];
            failures += 1;
            tokio::select! {_=tokio::time::sleep(Duration::from_secs(delay))=>{},_=app.access.stop.notified()=>{}}
            if !app.access.current(r#gen) {
                return;
            }
        }
    }

    /// Адрес - постоянный: регистрируем сервис один раз, потом только запускаем.
    async fn run_cp_once(app: &Arc<App>, r#gen: u64, cp: &crate::cloudpub::CloudPub) -> anyhow::Result<String> {
        if !cp.installed() {
            app.access.set(app, r#gen, "starting", Some("Скачиваем клиент CloudPub…".into()), None);
        }
        cp.ensure(&app.http).await?;
        if !app.access.current(r#gen) {
            return Ok(String::new());
        }
        let port = app.ports.0;
        let saved = app.db.setting_or("access.cp.url", "");
        // Истина - кабинет CloudPub: адрес там могли сменить, и сохранённый тогда устарел (проверка шла
        // по старому, не проходила, клиент перезапускался, а зрители видели «сервер недоступен»).
        let listed = Self::cp_listed(cp, port).await;
        let mut url = match listed {
            Ok(Some(u)) => u,
            _ if !saved.is_empty() => saved.clone(),
            Ok(None) => {
                app.access.set(app, r#gen, "starting", Some("Получаем постоянный адрес в CloudPub…".into()), None);
                cp.register(port).await?
            }
            Err(e) => return Err(e),
        };
        if url != saved {
            let _ = app.db.set_setting("access.cp.url", &url);
        }
        app.access.set(app, r#gen, "starting", Some("Подключаемся к CloudPub…".into()), None);
        kill_stale(&cp.pid_file(), "clo");
        let mut child = cp.run_command().stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null()).spawn()?;
        if let Some(pid) = child.id() {
            let _ = std::fs::write(cp.pid_file(), pid.to_string());
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
        for out in [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    let _ = tx.send(ANSI.replace_all(&l, "").trim().chars().take(1024).collect()).await;
                }
            });
        }
        drop(tx);
        let mut last_err = String::new();
        let mut online = false;
        let mut logs_open = true;
        let mut misses = 0u32;
        let mut check = tokio::time::interval(Duration::from_secs(15));
        loop {
            tokio::select! {
                line = rx.recv(), if logs_open => match line {
                    Some(l) => {
                        if crate::cloudpub::AUTH_ERROR.is_match(&l) {last_err = l; break;}
                        if l.to_lowercase().contains("error") || l.contains("Ошибка") {last_err = l.chars().take(200).collect();}
                        // Клиент сам пишет, по какому адресу опубликован наш порт.
                        if let Some(u) = crate::cloudpub::find_registered(&l, port)
                            && u != url {
                                url = Self::cp_changed(app, r#gen, u);
                                misses = 0;
                            }
                    }
                    None => logs_open = false,
                },
                _ = child.wait() => break,
                _ = app.access.stop.notified() => {},
                _ = check.tick() => {
                    let alive = app.http.get(format!("{url}/api/site")).timeout(Duration::from_secs(4)).send().await
                        .is_ok_and(|r|r.status().is_success() && r.headers().get("x-fsfy").is_some_and(|v|v=="1"));
                    if alive {misses=0;online=true;app.access.set(app,r#gen,"online",None,Some(Some(url.clone())));}
                    else {misses+=1;
                        // Не сменили ли адрес в кабинете, пока клиент работал: тогда сверяемся с новым, а не рвём связь.
                        if misses>=2
                            && let Ok(Some(u)) = Self::cp_listed(cp, port).await
                                && u != url {url = Self::cp_changed(app, r#gen, u); misses = 0;}
                        if misses>0 && ((online && misses>=2)||misses>=3) {app.access.set(app,r#gen,"retrying",Some("Восстанавливаем соединение; постоянный адрес сохранён".into()),Some(Some(url.clone())));}
                        if misses>=6 {last_err="Проверка соединения не прошла; перезапускаем клиент с прежним адресом".into();break;}
                    }
                }
            }
            if !app.access.current(r#gen) {
                let _ = child.kill().await;
                let _ = std::fs::remove_file(cp.pid_file());
                return Ok(String::new());
            }
        }
        let _ = child.kill().await;
        let _ = child.wait().await;
        let _ = std::fs::remove_file(cp.pid_file());
        Ok(last_err)
    }

    /// Адрес нашего порта по списку сервисов в кабинете CloudPub (`clo ls`), не дольше 20 с.
    async fn cp_listed(cp: &crate::cloudpub::CloudPub, port: u16) -> anyhow::Result<Option<String>> {
        tokio::time::timeout(Duration::from_secs(20), cp.registered(port))
            .await
            .unwrap_or_else(|_| Err(anyhow::anyhow!("CloudPub не показал список сервисов")))
    }

    /// Адрес сменился (в кабинете CloudPub): запомнить и показать новый в Nova.
    fn cp_changed(app: &Arc<App>, r#gen: u64, url: String) -> String {
        let _ = app.db.set_setting("access.cp.url", &url);
        app.access.set(
            app,
            r#gen,
            "starting",
            Some("Адрес в CloudPub изменился - проверяем новый".into()),
            Some(Some(url.clone())),
        );
        url
    }

    /// Вход в CloudPub почтой и паролем или ключом API. Пароль не сохраняется.
    pub async fn cp_login(app: &Arc<App>, email: &str, password: &str, token: &str) -> anyhow::Result<()> {
        let cp = crate::cloudpub::CloudPub::new(&app.data);
        cp.ensure(&app.http).await?;
        let out = if token.is_empty() { cp.login(email, password).await? } else { cp.set_token(token).await? };
        if !out.ok || !cp.logged_in() {
            let why = out.last_line();
            anyhow::bail!(
                "{}",
                if why.is_empty() {
                    "CloudPub не принял вход - проверьте почту и пароль".to_string()
                } else {
                    why
                }
            );
        }
        let _ = app.db.set_setting("access.mode", "cloudpub");
        Access::restart(app);
        Ok(())
    }

    pub async fn cp_logout(app: &Arc<App>) {
        let cp = crate::cloudpub::CloudPub::new(&app.data);
        if cp.installed() {
            let _ = cp.logout().await;
        }
        let _ = std::fs::remove_file(cp.conf());
        let _ = app.db.set_setting("access.cp.url", "");
        Access::restart(app);
    }

    // ---------- tuna.am ----------

    async fn run_tuna(app: Arc<App>, r#gen: u64) {
        let tuna = crate::tuna::Tuna::new(&app.data);
        let mut failures = 0usize;
        loop {
            let key = app.db.setting_or("access.tuna.key", "");
            if key.is_empty() {
                app.access.set(
                    &app,
                    r#gen,
                    "needs_login",
                    Some("Вставьте ключ API из кабинета tuna - это бесплатно".into()),
                    Some(None),
                );
                return;
            }
            let started = tokio::time::Instant::now();
            let err = match Self::run_tuna_once(&app, r#gen, &tuna, &key).await {
                Ok(e) => e,
                Err(e) => e.to_string(),
            };
            if !app.access.current(r#gen) {
                return;
            }
            // Узнали постоянный адрес аккаунта - сразу перезапуск уже с ним.
            if err == TUNA_GOT_SUB {
                failures = 0;
                continue;
            }
            if started.elapsed() >= Duration::from_secs(60) {
                failures = 0;
            }
            if crate::tuna::AUTH_ERROR.is_match(&err) {
                app.access.set(
                    &app,
                    r#gen,
                    "needs_login",
                    Some("tuna не принял ключ API - вставьте новый из кабинета".into()),
                    Some(None),
                );
                return;
            }
            let msg = if crate::tuna::TAKEN_ERROR.is_match(&err) {
                let _ = app.db.set_setting("access.tuna.sub", "");
                "Этот адрес tuna принадлежит другому аккаунту - узнаём адрес вашего".to_string()
            } else if err.is_empty() {
                "Связь с tuna прервалась - переподключаемся".to_string()
            } else {
                format!("tuna: {err} - переподключаемся")
            };
            app.access.set(&app, r#gen, "retrying", Some(msg), Some(None));
            let delay = BACKOFF[failures.min(BACKOFF.len() - 1)];
            failures += 1;
            tokio::select! {_=tokio::time::sleep(Duration::from_secs(delay))=>{},_=app.access.stop.notified()=>{}}
            if !app.access.current(r#gen) {
                return;
            }
        }
    }

    /// Один запуск клиента tuna. Постоянный адрес аккаунта неизвестен - запуск без него: клиент сам подскажет
    /// `--subdomain=<имя>`, запоминаем и перезапускаем с ним (адрес больше не меняется).
    async fn run_tuna_once(app: &Arc<App>, r#gen: u64, tuna: &crate::tuna::Tuna, key: &str) -> anyhow::Result<String> {
        if !tuna.installed() {
            app.access.set(app, r#gen, "starting", Some("Скачиваем клиент tuna…".into()), None);
        }
        let bin = tuna.ensure(&app.http).await?;
        if !app.access.current(r#gen) {
            return Ok(String::new());
        }
        let sub = app.db.setting_or("access.tuna.sub", "");
        app.access.set(app, r#gen, "starting", Some("Подключаемся к tuna…".into()), None);
        kill_stale(&tuna.pid_file(), "tuna");
        let mut cmd = crate::library::probe::command(&bin);
        cmd.args(["http", &app.ports.0.to_string(), "--location=ru", "--inspect=false", "--log=stdout"]);
        if !sub.is_empty() {
            cmd.arg(format!("--subdomain={sub}"));
        }
        let mut child = cmd
            .env("TUNA_API_KEY", key)
            .env("TUNA_TUI", "0")
            .env("NONINTERACTIVE", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null())
            .spawn()?;
        if let Some(pid) = child.id() {
            let _ = std::fs::write(tuna.pid_file(), pid.to_string());
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
        for out in [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    let _ = tx.send(ANSI.replace_all(&l, "").trim().chars().take(1024).collect()).await;
                }
            });
        }
        drop(tx);
        let mut last_err = String::new();
        let mut url: Option<String> = None;
        let mut online = false;
        let mut logs_open = true;
        let mut misses = 0u32;
        let mut check = tokio::time::interval(Duration::from_secs(15));
        let result = loop {
            tokio::select! {
                line = rx.recv(), if logs_open => match line {
                    Some(l) => {
                        if crate::tuna::TAKEN_ERROR.is_match(&l) || crate::tuna::AUTH_ERROR.is_match(&l) {
                            break l.chars().take(200).collect::<String>();
                        }
                        if sub.is_empty()
                            && let Some(c) = crate::tuna::FREE_SUB.captures(&l) {
                                let _ = app.db.set_setting("access.tuna.sub", &c[1]);
                                break TUNA_GOT_SUB.to_string();
                            }
                        if let Some(m) = crate::tuna::URL.find(&l) {
                            let u = m.as_str().to_string();
                            if sub.is_empty() || u.starts_with(&format!("https://{sub}.")) {
                                let _ = app.db.set_setting("access.tuna.url", &u);
                                app.access.set(app, r#gen, "starting", Some("Проверяем адрес tuna…".into()), Some(Some(u.clone())));
                                url = Some(u);
                            }
                        } else if l.to_lowercase().contains("error") {
                            last_err = l.chars().take(200).collect();
                        }
                    }
                    None => logs_open = false,
                },
                _ = child.wait() => break last_err.clone(),
                _ = app.access.stop.notified() => {},
                _ = check.tick() => if let Some(u) = &url {
                    // Свой сайт отвечает через туннель (метка `X-Fsfy`); заголовок пропускает страницу-предупреждение
                    // бесплатного тарифа tuna.
                    let alive = app.http.get(format!("{u}/api/site")).header("tuna-skip-browser-warning", "1")
                        .timeout(Duration::from_secs(6)).send().await
                        .is_ok_and(|r| r.status().is_success() && r.headers().get("x-fsfy").is_some_and(|v| v == "1"));
                    if alive { misses = 0; online = true; app.access.set(app, r#gen, "online", None, Some(Some(u.clone()))); }
                    else {
                        misses += 1;
                        if (online && misses >= 2) || misses >= 3 {
                            app.access.set(app, r#gen, "retrying", Some("Восстанавливаем соединение; адрес сохранён".into()), Some(Some(u.clone())));
                        }
                        if misses >= 6 { break "Проверка соединения не прошла; перезапускаем клиент".into(); }
                    }
                },
            }
            if !app.access.current(r#gen) {
                break String::new();
            }
        };
        let _ = child.kill().await;
        let _ = child.wait().await;
        let _ = std::fs::remove_file(tuna.pid_file());
        Ok(result)
    }

    /// Забыть ключ и адрес tuna (выход).
    pub fn tuna_logout(app: &Arc<App>) {
        for k in ["access.tuna.key", "access.tuna.sub", "access.tuna.url"] {
            let _ = app.db.set_setting(k, "");
        }
        Access::restart(app);
    }

    // ---------- вход в fxTunnel через браузер ----------

    pub async fn start_login(app: &Arc<App>) -> anyhow::Result<LoginView> {
        let v: serde_json::Value = app
            .http
            .post(format!("{FX_API}/api/auth/device/code"))
            .header("Accept", "application/json")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let code = v["user_code"]
            .as_str()
            .filter(|c| !c.is_empty())
            .ok_or_else(|| anyhow::anyhow!("fxTunnel не выдал код входа"))?;
        let session = v["session_id"].as_str().unwrap_or_default().to_string();
        let lv = LoginView {
            code: code.to_string(),
            url: v["auth_url"].as_str().unwrap_or(FX_API).to_string(),
            expires_at: now_ms() + v["expires_in"].as_i64().unwrap_or(600) * 1000,
        };
        app.access.inner.lock().login = Some(lv.clone());
        let a = app.clone();
        let expires = lv.expires_at;
        tokio::spawn(async move {
            while now_ms() < expires {
                tokio::time::sleep(Duration::from_secs(3)).await;
                let r =
                    a.http.get(format!("{FX_API}/api/auth/device/token")).query(&[("session", &session)]).send().await;
                let Ok(r) = r else { continue };
                let Ok(j) = r.json::<serde_json::Value>().await else {
                    continue;
                };
                match j["status"].as_str() {
                    Some("authorized") => {
                        if let Some(t) = j["token"].as_str() {
                            let _ = a.db.set_setting("access.fx.token", t);
                            if a.db.setting_or("access.fx.sub", "").is_empty() {
                                let _ = a.db.set_setting("access.fx.sub", &suggest_subdomain());
                            }
                        }
                        a.access.inner.lock().login = None;
                        let _ = a.db.set_setting("access.mode", "fxtunnel");
                        Access::restart(&a);
                        return;
                    }
                    Some("expired") => break,
                    _ => {}
                }
            }
            a.access.inner.lock().login = None;
        });
        Ok(lv)
    }

    pub fn logout(app: &Arc<App>) {
        let _ = app.db.set_setting("access.fx.token", "");
        Access::restart(app);
    }
}

pub fn suggest_subdomain() -> String {
    format!("kino-{}", crate::util::human_code(5).to_lowercase())
}

/// Клиент туннеля с прошлого запуска (после аварийного выхода) занимает адрес - останавливаем,
/// если это действительно он.
fn kill_stale(pid_file: &std::path::Path, name: &str) {
    let Ok(s) = std::fs::read_to_string(pid_file) else {
        return;
    };
    let Ok(pid) = s.trim().parse::<u32>() else {
        return;
    };
    let _ = std::fs::remove_file(pid_file);
    #[cfg(unix)]
    {
        let out = std::process::Command::new("ps").args(["-p", &pid.to_string(), "-o", "comm="]).output();
        if out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(name)) {
            let _ = std::process::Command::new("kill").arg(pid.to_string()).status();
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .creation_flags(0x0800_0000)
            .output();
        if out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains(name)) {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .creation_flags(0x0800_0000)
                .status();
        }
    }
}

impl Access {
    /// Остановить туннель при выходе из программы.
    pub fn shutdown(&self) {
        self.inner.lock().r#gen += 1;
        self.stop.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_client_output() {
        let l = ANSI.replace_all("\u{1b}[32m  HTTPS: https://kino-ab12.fxtun.ru\u{1b}[0m", "").trim().to_string();
        assert_eq!(&HTTPS_URL.captures(&l).unwrap()[1], "https://kino-ab12.fxtun.ru");
        assert!(AUTH_ERROR.is_match("error: invalid token"));
        assert!(TAKEN_ERROR.is_match("subdomain is already taken"));
        assert!(SUBDOMAIN.is_match(&suggest_subdomain()));
        assert!(!SUBDOMAIN.is_match("-bad"));
    }
}
