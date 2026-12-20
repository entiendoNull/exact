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
