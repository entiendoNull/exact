#![cfg(not(target_arch = "wasm32"))]

use exact_game_core::{data, Identity, Player};
use exact_game_drift::{Args, Drift, SEED};
use exact_game_session::{Bindings, Origin, PlayerSettings, Session};

fn bindings(key: &str) -> Bindings {
    let mut bindings = Bindings::new();
    bindings.bind_action(Player(0), "right", key).unwrap();
    bindings
}

fn session() -> Session {
    let mut session = Session::new(1, 0);
    let args = data::encode(&Args::default());
    session
        .make(|| Ok(Origin::of::<Drift>(Identity::default(), args, SEED, |_| {})))
        .unwrap();
    session
}

#[test]
fn settings_round_trip_bindings_and_sorted_last_volumes() {
    let mut settings = PlayerSettings::new(Some(bindings("KeyD")));
    settings.set_volume(9, 250).unwrap();
    settings.set_volume(2, 700).unwrap();
    settings.set_volume(9, 600).unwrap();
    let decoded = PlayerSettings::decode(&settings.encode()).unwrap();
    assert_eq!(
        decoded.bindings().unwrap().to_text(),
        bindings("KeyD").to_text()
    );
    assert_eq!(
        decoded
            .volumes()
            .iter()
            .map(|v| (v.bus, v.level))
            .collect::<Vec<_>>(),
        [(2, 700), (9, 600)]
    );
}

#[test]
fn restored_settings_change_no_world_hash_or_save() {
    let mut plain = session();
    plain.devices(bindings("ArrowRight")).unwrap();
    let (hash, save) = (plain.hash().unwrap(), plain.save().unwrap());
    let mut restored = session();
    let mut settings = PlayerSettings::new(Some(bindings("KeyD")));
    settings.set_volume(0, 375).unwrap();
    restored.restore_settings(settings).unwrap();
    assert_eq!(restored.hash().unwrap(), hash);
    assert_eq!(restored.save().unwrap(), save);
}

#[test]
fn a_rebinding_is_in_the_settings_but_not_the_save() {
    let mut session = session();
    session.devices(bindings("ArrowRight")).unwrap();
    let before = session.save().unwrap();
    session.rebind(bindings("KeyD")).unwrap();
    assert_eq!(
        session.settings().bindings().unwrap().to_text(),
        bindings("KeyD").to_text()
    );
    assert_eq!(session.save().unwrap(), before);
}

#[test]
fn malformed_settings_and_an_out_of_range_volume_are_coded_refusals() {
    let error = PlayerSettings::decode(b"not settings").unwrap_err();
    assert_eq!(error.code(), "E0184");
    let mut settings = PlayerSettings::default();
    assert_eq!(settings.set_volume(7, 1001).unwrap_err().code(), "E0189");
}

fn table(rows: &[(&str, &str)]) -> Bindings {
    let mut table = Bindings::new();
    for (target, key) in rows {
        table.bind_action(Player(0), target, key).unwrap();
    }
    table
}

/// Settings bytes written by hand: the table, no volume, and with `unbound` the
/// version 2 list of removed targets.
fn record(table: &Bindings, unbound: &[(u8, &str)]) -> Vec<u8> {
    let text = table.to_text();
    let mut bytes = b"EXACT3PS".to_vec();
    bytes.extend([1 + u8::from(!unbound.is_empty()), 1]);
    bytes.extend((text.len() as u32).to_le_bytes());
    bytes.extend(text.as_bytes());
    bytes.extend(0u32.to_le_bytes());
    if !unbound.is_empty() {
        bytes.extend((unbound.len() as u32).to_le_bytes());
    }
    for (player, name) in unbound {
        bytes.push(*player);
        bytes.extend((name.len() as u32).to_le_bytes());
        bytes.extend(name.as_bytes());
    }
    bytes
}

#[test]
fn settings_with_nothing_removed_keep_the_version_1_bytes() {
    const PINNED: &[u8] =
        b"EXACT3PS\x01\x01\x15\0\0\0p0 action right KeyD\n\x01\0\0\0\x07\0\0\0\0\0\0\0\xe5\x01";
    let mut settings = PlayerSettings::new(Some(bindings("KeyD")));
    settings.set_volume(7, 485).unwrap();
    assert_eq!(settings.encode(), PINNED);
    assert_eq!(PlayerSettings::decode(PINNED).unwrap(), settings);

    // A rebinding that keeps every target writes the same version.
    let mut session = session();
    session.devices(bindings("ArrowRight")).unwrap();
    session.rebind(bindings("KeyD")).unwrap();
    assert_eq!(session.settings().encode(), record(&bindings("KeyD"), &[]));
}

#[test]
fn a_rebinding_records_each_target_it_removes_until_it_is_bound_again() {
    let all = table(&[("right", "KeyD"), ("left", "KeyA"), ("gust", "Space")]);
    let mut session = session();
    session.devices(all.clone()).unwrap();
    session.rebind(bindings("KeyD")).unwrap();
    let removed = session.settings();
    let bytes = removed.encode();
    assert_eq!(
        bytes,
        record(&bindings("KeyD"), &[(0, "gust"), (0, "left")])
    );
    assert_eq!(PlayerSettings::decode(&bytes).unwrap(), removed);

    // A target stays removed across a rebinding that does not name it.
    let two = table(&[("right", "KeyD"), ("left", "KeyA")]);
    session.rebind(two.clone()).unwrap();
    assert_eq!(session.settings().encode(), record(&two, &[(0, "gust")]));
    session.rebind(all.clone()).unwrap();
    assert_eq!(session.settings().encode(), record(&all, &[]));

    // Stating the table anew forgets what was removed under the old one.
    session.rebind(bindings("KeyD")).unwrap();
    session.devices(two.clone()).unwrap();
    assert_eq!(session.settings().encode(), record(&two, &[]));
}

/// A host may install the game's stated table before it restores the kept one.
/// The targets only the stated table has were not removed by the player.
#[test]
fn restoring_over_a_stated_table_marks_none_of_its_targets_removed() {
    let stated = table(&[("right", "KeyD"), ("left", "KeyA"), ("gear", "KeyI")]);
    for kept in [
        record(&bindings("KeyD"), &[]),
        record(&bindings("KeyD"), &[(0, "left")]),
    ] {
        let mut hosted = session();
        hosted.devices(stated.clone()).unwrap();
        let settings = PlayerSettings::decode(&kept).unwrap();
        hosted.restore_settings(settings).unwrap();
        assert_eq!(hosted.settings().encode(), kept);

        let mut bare = session();
        let settings = PlayerSettings::decode(&kept).unwrap();
        bare.restore_settings(settings).unwrap();
        assert_eq!(bare.settings().encode(), kept);
    }

    // Settings kept with no table leave the stated table in place, which may bind
    // a target the record lists, so a record with no table is refused.
    let mut hosted = session();
    hosted.devices(stated.clone()).unwrap();
    hosted.restore_settings(PlayerSettings::default()).unwrap();
    let bytes = hosted.settings().encode();
    assert_eq!(bytes, record(&stated, &[]));
    PlayerSettings::decode(&bytes).unwrap();
    let mut absent = b"EXACT3PS\x02\0".to_vec();
    absent.extend([0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 4, 0, 0, 0]);
    absent.extend(b"left");
    let error = PlayerSettings::decode(&absent).unwrap_err();
    assert!(error.to_string().contains("follow absent bindings"));
}

#[test]
fn a_malformed_version_2_record_is_refused() {
    let entry = |name: &str| {
        let mut bytes = vec![0];
        bytes.extend((name.len() as u32).to_le_bytes());
        bytes.extend(name.as_bytes());
        bytes
    };
    let list = |count: u32, entries: &[&[u8]]| {
        let mut bytes = record(&bindings("KeyD"), &[]);
        bytes[8] = 2;
        bytes.extend(count.to_le_bytes());
        bytes.extend(entries.concat());
        bytes
    };
    let (gust, left) = (&entry("gust")[..], &entry("left")[..]);
    let good = list(2, &[gust, left]);
    assert_eq!(good, record(&bindings("KeyD"), &[(0, "gust"), (0, "left")]));
    PlayerSettings::decode(&good).unwrap();

    let mut version = good.clone();
    version[8] = 3;
    let cases = [
        (version, "the header or version differs"),
        (list(0, &[]), "the unbound count is zero"),
        (list(9, &[gust]), "exceeds the bytes left"),
        (list(1, &[&[0, 9, 0, 0, 0, b'g']]), "the bytes end early"),
        (list(2, &[gust, gust]), "ascending order"),
        (list(2, &[left, gust]), "ascending order"),
        (list(1, &[&entry("right")]), "is also bound"),
        (list(1, &[&[0, 1, 0, 0, 0, 0xff]]), "is not a name"),
        (list(1, &[&entry("a b")]), "is not a name"),
        (list(1, &[&entry("")]), "is not a name"),
        (list(1, &[gust, left]), "bytes follow the last entry"),
    ];
    for (bytes, why) in cases {
        let error = PlayerSettings::decode(&bytes).unwrap_err();
        assert_eq!(error.code(), "E0184");
        assert!(error.to_string().contains(why), "{why}: {error}");
    }
}

fn parsed(text: &str) -> Bindings {
    Bindings::parse(text).unwrap()
}

/// The kept table after it takes what `stated` adds, and each line left out.
fn merged(kept: &str, stated: &str) -> (String, Vec<String>) {
    let mut settings = PlayerSettings::new(Some(parsed(kept)));
    let left = settings.add_stated(&parsed(stated));
    (settings.bindings().unwrap().to_text(), left)
}

#[test]
fn a_new_stated_target_takes_each_control_the_kept_table_leaves_free() {
    let kept = "p0 action walk KeyB\np0 action right KeyD\np1 action right KeyD\n";
    // `walk` moved to KeyW in the stated table; the kept `walk` stays on KeyB.
    let stated = "p0 action walk KeyW\np0 action right KeyD\np1 action right KeyD\n\
        p0 action gear KeyI\np0 action gear KeyG\n\
        p0 action journal KeyB\np0 action journal Tab\n\
        p1 action journal KeyB\np2 action right KeyD\np2 action gear KeyI\n";
    let adds = "p0 action gear KeyI\np0 action gear KeyG\np0 action journal Tab\n\
        p1 action journal KeyB\np2 action right KeyD\np2 action gear KeyI\n";
    let (table, left) = merged(kept, stated);
    assert_eq!(table, parsed(&format!("{kept}{adds}")).to_text());
    assert_eq!(
        left,
        ["p0 `journal` is not bound to `KeyB`: the kept bindings give `KeyB` to `walk`; fix: rebind `walk` to free `KeyB`, or state `journal` on another control"]
    );

    // The merged table has every stated target, so a second merge changes nothing.
    assert_eq!(merged(&table, stated), (table.clone(), vec![]));

    // With no kept table every stated row is new.
    let mut settings = PlayerSettings::default();
    assert!(settings.add_stated(&parsed(stated)).is_empty());
    assert_eq!(settings.bindings(), Some(&parsed(stated)));
}

#[test]
fn an_axis_is_added_whole_or_left_out_and_a_changed_kind_adds_nothing() {
    let kept = "p0 action jump KeyW\np0 action aim KeyQ\np0 axis look PointerMotion\n";
    let stated = "p0 composite move KeyW KeyS KeyA KeyD\n\
        p0 axis move GamepadLeftStick dead_zone=0.2\n\
        p0 composite pan ArrowUp ArrowDown ArrowLeft ArrowRight scale=2\n\
        p0 axis zoom WheelTravel scale=0.5\n\
        p0 axis aim GamepadRightStick\n\
        p0 action look KeyL\np0 action look KeyK\n";
    let adds = "p0 axis move GamepadLeftStick dead_zone=0.2\n\
        p0 composite pan ArrowUp ArrowDown ArrowLeft ArrowRight scale=2\n\
        p0 axis zoom WheelTravel scale=0.5\n";
    let (table, left) = merged(kept, stated);
    assert_eq!(table, parsed(&format!("{kept}{adds}")).to_text());
    assert_eq!(
        left,
        [
            "p0 `look` is stated as an action and kept as an axis, so it is not added; fix: state it under a new name",
            "p0 `aim` is stated as an axis and kept as an action, so it is not added; fix: state it under a new name",
            "p0 `move` is not bound to `KeyW/KeyS/KeyA/KeyD`: the kept bindings give `KeyW` to `jump`; fix: rebind `jump` to free `KeyW`, or state `move` on another control",
        ]
    );
}

#[test]
fn a_removed_target_stays_out_and_a_target_left_out_whole_is_tried_again() {
    let stated = "p0 action right KeyD\np0 action gust Space\np0 action gear KeyI\n";
    let removed = record(&bindings("KeyD"), &[(0, "gust")]);
    let mut settings = PlayerSettings::decode(&removed).unwrap();
    assert!(settings.add_stated(&parsed(stated)).is_empty());
    let with_gear = parsed("p0 action right KeyD\np0 action gear KeyI\n");
    assert_eq!(settings.encode(), record(&with_gear, &[(0, "gust")]));

    // `map` got no control, so it is new again once the player frees KeyB.
    // `journal` got Tab, so it is a kept target and its rows stay as they are.
    let stated = "p0 action map KeyB\np0 action journal KeyN\np0 action journal Tab\n";
    let (table, left) = merged("p0 action walk KeyB\np0 action run KeyN\n", stated);
    let journal = "p0 action journal Tab\n";
    assert_eq!(
        table,
        parsed(&format!(
            "p0 action walk KeyB\np0 action run KeyN\n{journal}"
        ))
        .to_text()
    );
    assert_eq!(
        left,
        [
            "p0 `map` is not bound to `KeyB`: the kept bindings give `KeyB` to `walk`; fix: rebind `walk` to free `KeyB`, or state `map` on another control",
            "p0 `journal` is not bound to `KeyN`: the kept bindings give `KeyN` to `run`; fix: rebind `run` to free `KeyN`, or state `journal` on another control",
        ]
    );
    let freed = format!("p0 action walk KeyW\np0 action run KeyR\n{journal}");
    let (table, left) = merged(&freed, stated);
    assert_eq!(
        table,
        parsed(&format!("{freed}p0 action map KeyB\n")).to_text()
    );
    assert!(left.is_empty(), "{left:?}");
}
