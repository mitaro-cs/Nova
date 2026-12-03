mod common;
use serde_json::json;

/// Доступ через tuna.am: без ключа включить нельзя, с ключом - режим `tuna`, ключ наружу не отдаётся,
/// смена ключа забывает адрес прежнего аккаунта, выход стирает всё.
#[tokio::test(flavor = "multi_thread")]
async fn tuna_mode_needs_key_and_logout_forgets_it() {
    let dir = tempfile::tempdir().unwrap();
    let (running, mut host) = common::start(dir.path()).await;
    let app = running.app.clone();

    let r = host.send("PUT", "/api/admin/access", json!({"mode": "tuna"})).await;
    assert_eq!(r.status(), 400, "без ключа tuna не включается");
    let r = host.send("PUT", "/api/admin/access", json!({"mode": "tuna", "key": "short"})).await;
    assert_eq!(r.status(), 400, "обрывок ключа не принимается");

    let r = host.send("PUT", "/api/admin/access", json!({"mode": "tuna", "key": "tak_0123456789abcdef"})).await;
    assert!(r.status().is_success());
    let v: serde_json::Value = r.json().await.unwrap();
    assert_eq!(v["mode"], "tuna");
    assert_eq!(v["tunaKey"], true);
    assert!(!v.to_string().contains("tak_0123456789abcdef"), "ключ API не уходит в ответ");

    // Адрес аккаунта узнан, потом ключ сменили - адрес прежнего аккаунта забыт.
    app.db.set_setting("access.tuna.sub", "brave-otter-4821").unwrap();
    app.db.set_setting("access.tuna.url", "https://brave-otter-4821.ru.tuna.am").unwrap();
    assert_eq!(host.json("/api/admin/access").await["tunaSub"], "brave-otter-4821");
    host.send("PUT", "/api/admin/access", json!({"mode": "tuna", "key": "tak_0123456789abcdef"})).await;
    assert_eq!(host.json("/api/admin/access").await["tunaSub"], "brave-otter-4821", "тот же ключ - адрес прежний");
    host.send("PUT", "/api/admin/access", json!({"mode": "tuna", "key": "tak_another_account_key"})).await;
    assert_eq!(host.json("/api/admin/access").await["tunaSub"], "", "другой ключ - адрес узнаем заново");

    let r = host.send("POST", "/api/admin/access/tuna/logout", json!({})).await;
    assert!(r.status().is_success());
    let v = host.json("/api/admin/access").await;
    assert_eq!(v["tunaKey"], false);
    assert_eq!(app.db.setting_or("access.tuna.key", ""), "");
    running.shutdown().await;
}
