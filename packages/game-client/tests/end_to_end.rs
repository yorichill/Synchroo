//! The client against a real Synchro server and a seed with Horizon Zero Dawn, the game
//! being a fake memory the test plays in.

use std::collections::BTreeMap;
use std::time::Duration;

use engine_generator::config::GameConfig;
use engine_generator::{Generator, PlayerSettings};
use game_client::addresses::Addresses;
use game_client::bridge::Bridge;
use game_client::client::{run, ClientConfig, Event};
use game_client::memory::FakeMemory;
use net_server::{MultiData, SynchroServer};
use tokio::sync::{mpsc, oneshot};

const B: u64 = FakeMemory::BASE;

/// Every check at its own byte from 0x1000, every item at its own byte from 0x8000,
/// health at 0x9000 (f32), goal at 0x9100.
fn addresses(config: &GameConfig) -> Addresses {
    let mut a = Addresses::template(config, &["HorizonZeroDawn.exe"]);
    for (i, c) in a.checks.values_mut().enumerate() {
        c.at.path = vec![0x1000 + i as u64];
    }
    for (i, g) in a.items.values_mut().enumerate() {
        g.at.path = vec![0x8000 + i as u64 * 4];
        g.at.kind = game_client::addresses::Kind::U32;
        g.op = game_client::addresses::Op::Add;
    }
    let mut hp = a.health.take().unwrap();
    hp.path = vec![0x9000];
    hp.kind = game_client::addresses::Kind::F32;
    a.health = Some(hp);
    a.goal.as_mut().unwrap().at.path = vec![0x9100];
    a
}

/// Next event matching `want`, skipping the others.
async fn wait_for(
    rx: &mut mpsc::UnboundedReceiver<(usize, Event)>,
    want: impl Fn(usize, &Event) -> bool,
) -> (usize, Event) {
    loop {
        let (p, e) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out"))
            .unwrap();
        if want(p, &e) {
            return (p, e);
        }
    }
}

#[tokio::test]
async fn checks_items_deathlink_and_goal_go_through_the_server() {
    let config = GameConfig::from_yaml(game_client::HZD_CONFIG).unwrap();
    let players = ["Aloy", "Sylens"]
        .iter()
        .map(|n| PlayerSettings {
            name: n.to_string(),
            game: "horizon-zero-dawn".into(),
            options: BTreeMap::new(),
        })
        .collect::<Vec<_>>();
    let seed = Generator::new(7)
        .generate(std::slice::from_ref(&config), &players, Default::default())
        .unwrap();
    let data = MultiData::from_json(&serde_json::to_string(&seed.multidata).unwrap()).unwrap();
    let server = SynchroServer::bind("127.0.0.1:0".parse().unwrap(), data, None)
        .await
        .unwrap()
        .spawn()
        .unwrap();
    let url = format!("ws://{}", server.addr);

    let addr = addresses(&config);
    let check_names: Vec<String> = addr.checks.keys().cloned().collect();
    let item_names: Vec<String> = addr.items.keys().cloned().collect();

    // Two players, each with their own game and client.
    let mut games = vec![];
    let (tx, mut rx) = mpsc::unbounded_channel::<(usize, Event)>();
    let mut stops = vec![];
    for (p, name) in ["Aloy", "Sylens"].into_iter().enumerate() {
        let mem = FakeMemory::new();
        games.push(mem.clone());
        let mut cfg = ClientConfig::new(&url, name);
        cfg.death_link = true;
        cfg.poll = Duration::from_millis(20);
        let mut bridge = Bridge::new(mem, addr.clone());
        let tx = tx.clone();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        stops.push(stop_tx);
        tokio::spawn(async move {
            run(
                cfg,
                &mut bridge,
                |e| {
                    let _ = tx.send((p, e));
                },
                async {
                    let _ = stop_rx.await;
                },
            )
            .await
            .unwrap();
        });
    }
    wait_for(&mut rx, |p, e| {
        p == 0 && matches!(e, Event::Connected { .. })
    })
    .await;
    wait_for(&mut rx, |p, e| {
        p == 1 && matches!(e, Event::Connected { .. })
    })
    .await;

    // Aloy does every check in her game: each item placed there reaches its owner.
    let aloy = &games[0];
    for i in 0..check_names.len() {
        aloy.put(B + 0x1000 + i as u64, &[1]);
    }
    let mut checked = 0;
    let mut sylens_got = 0;
    let expected_for_sylens = seed.multidata.locations[&1]
        .values()
        .filter(|pl| pl.player == 2)
        .count();
    while checked < check_names.len() || sylens_got < expected_for_sylens {
        let (p, e) = wait_for(&mut rx, |_, e| {
            matches!(e, Event::Checked(_) | Event::Received { .. })
        })
        .await;
        match e {
            Event::Checked(_) if p == 0 => checked += 1,
            Event::Received { given, .. } if p == 1 => {
                assert!(given);
                sylens_got += 1;
            }
            _ => {}
        }
    }
    // Sylens's memory now holds those items.
    let total: u32 = (0..item_names.len())
        .map(|i| {
            let b = games[1].get(B + 0x8000 + i as u64 * 4, 4);
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        })
        .sum();
    assert_eq!(total as usize, expected_for_sylens);

    // DeathLink: Aloy dies, Sylens's health drops to 0.
    games[1].put(B + 0x9000, &50f32.to_le_bytes());
    aloy.put(B + 0x9000, &100f32.to_le_bytes());
    tokio::time::sleep(Duration::from_millis(100)).await;
    aloy.put(B + 0x9000, &0f32.to_le_bytes());
    wait_for(&mut rx, |p, e| {
        p == 1 && matches!(e, Event::DeathReceived(who) if who == "Aloy")
    })
    .await;
    assert_eq!(games[1].get(B + 0x9000, 4), 0f32.to_le_bytes());

    // Goal.
    aloy.put(B + 0x9100, &[1]);
    wait_for(&mut rx, |p, e| p == 0 && *e == Event::Goal).await;

    for s in stops {
        let _ = s.send(());
    }
}

async fn solo_server() -> (net_server::ServerHandle, GameConfig) {
    let config = GameConfig::from_yaml(game_client::HZD_CONFIG).unwrap();
    let players = vec![PlayerSettings {
        name: "Aloy".into(),
        game: "horizon-zero-dawn".into(),
        options: BTreeMap::new(),
    }];
    let seed = Generator::new(3)
        .generate(std::slice::from_ref(&config), &players, Default::default())
        .unwrap();
    let data = MultiData::from_json(&serde_json::to_string(&seed.multidata).unwrap()).unwrap();
    let server = SynchroServer::bind("127.0.0.1:0".parse().unwrap(), data, None)
        .await
        .unwrap()
        .spawn()
        .unwrap();
    (server, config)
}

#[tokio::test]
async fn an_unknown_player_is_refused() {
    let (server, config) = solo_server().await;
    let mut bridge = Bridge::new(FakeMemory::new(), addresses(&config));
    let err = run(
        ClientConfig::new(&server.addr.to_string(), "Nobody"),
        &mut bridge,
        |_| {},
        std::future::pending(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("refusée"), "{err}");
}

#[tokio::test]
async fn items_are_not_given_twice_after_a_restart() {
    let (server, config) = solo_server().await;
    let state = std::env::temp_dir().join(format!("synchro-hzd-state-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&state);
    let mem = FakeMemory::new();
    for i in 0..10 {
        mem.put(B + 0x1000 + i, &[1]);
    }
    let play = |mem: FakeMemory| {
        let mut cfg = ClientConfig::new(&server.addr.to_string(), "Aloy");
        cfg.poll = Duration::from_millis(20);
        cfg.state_file = Some(state.clone());
        let addr = addresses(&config);
        async move {
            let mut bridge = Bridge::new(mem, addr);
            let mut events = vec![];
            run(
                cfg,
                &mut bridge,
                |e| events.push(e),
                tokio::time::sleep(Duration::from_millis(400)),
            )
            .await
            .unwrap();
            events
        }
    };
    let first = play(mem.clone()).await;
    let given = first
        .iter()
        .filter(|e| matches!(e, Event::Received { .. }))
        .count();
    assert_eq!(given, 10, "{first:?}");
    let second = play(mem.clone()).await;
    assert!(
        !second
            .iter()
            .any(|e| matches!(e, Event::Received { .. } | Event::Checked(_))),
        "{second:?}"
    );
    let _ = std::fs::remove_file(&state);
}
