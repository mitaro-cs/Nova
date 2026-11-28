mod common;
use serde_json::json;

/// «Монтажный стол»: просмотр по ссылке попадает в день клипом зрителя, «Разговор» находит, кто смотрел фильм.
#[tokio::test(flavor = "multi_thread")]
async fn day_shows_clips_and_who_watched() {
    let dir = tempfile::tempdir().unwrap();
    let (running, mut host) = common::start(dir.path()).await;
    let profile: i64 =
        running.app.db.with(|c| c.query_row("SELECT id FROM profiles LIMIT 1", [], |r| r.get(0))).unwrap();
    let link: i64 = running
        .app
        .db
        .with(|c| {
            c.execute("INSERT INTO ext_titles(id,kind,title,updated_at) VALUES('tt0816692','movie','Интерстеллар',0)", [])?;
            c.execute(
                "INSERT INTO links(ext_id,kind,url,label,added_by,added_at) VALUES('tt0816692','direct','https://example.com/i.mp4','Интерстеллар',?1,0)",
                [profile],
            )?;
            Ok::<_, rusqlite::Error>(c.last_insert_rowid())
        })
        .unwrap();
    for pos in [60.0, 120.0] {
        let r = host
            .send("PUT", &format!("/api/links/{link}/progress"), json!({"position": pos, "duration": 9000.0}))
            .await;
        assert!(r.status().is_success());
    }
    let day = host.json("/api/admin/day?tz=0").await;
    let viewers = day["viewers"].as_array().unwrap();
    assert_eq!(viewers.len(), 1, "{day}");
    let clips = viewers[0]["clips"].as_array().unwrap();
    assert_eq!(clips.len(), 1, "два сохранения подряд - один клип");
    assert_eq!(clips[0]["title"], "Интерстеллар");
    assert_eq!(clips[0]["href"], "/ext/tt0816692");
    assert!(clips[0]["to"].as_i64() > clips[0]["from"].as_i64());
    // Вчера - пусто.
    let y = host.json("/api/admin/day?tz=0&date=2020-01-01").await;
    assert!(y["viewers"].as_array().unwrap().is_empty());

    let who = host.json("/api/admin/watched-by?q=интер").await;
    assert_eq!(who[0]["title"], "Интерстеллар");
    assert_eq!(who[0]["people"].as_array().unwrap().len(), 1);
    // Зрителю - нельзя.
    let base = format!("http://127.0.0.1:{}", running.app.ports.0);
    let anon = common::Client::new(base);
    assert_eq!(anon.get("/api/admin/day").await.status(), 401);
}
