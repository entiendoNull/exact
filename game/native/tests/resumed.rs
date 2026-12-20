//! A held run that loads a save continues a script's controls with no press: the
//! script's `held` lines state the keys, buttons and pads down at the load. Each
//! `seeded_` test is a failure a check refuses.
mod common;

use common::*;
use exact_game_core::{Game, Player};
use exact_game_native::{held, Options, Seed};
use exact_game_session::{GamepadAxis, GamepadButton, Held, PointerButton};

type Check = Result<(), String>;

macro_rules! ensure {
    ($cond:expr, $($why:tt)+) => {
        if !$cond {
            return Err(format!($($why)+));
        }
    };
}

#[cfg(debug_assertions)]
fn refused(check: Check, why: &str) {
    let error = check.expect_err("the seeded failure was not refused");
    assert!(error.contains(why), "refused for another reason: {error}");
}

/// The fixture with its left mouse button bound to `right`, a pad's south button
/// to `gust` and its left stick to `steer`.
fn options() -> Options<Drift> {
    let mut options = drift(DriftArgs::default());
    let bindings = options.bindings.as_mut().unwrap();
    let player = Player(0);
    bindings.bind_action(player, "right", "MouseLeft").unwrap();
    bindings
        .bind_action(player, "gust", "GamepadSouth")
        .unwrap();
    let axis = exact_game_input::AxisConfig::new(0.25, 1.0).unwrap();
    bindings
        .bind_axis(player, "steer", "GamepadLeftStick", axis)
        .unwrap();
    options
}

/// One held run of `script` for `ticks`, from `load` if given, saved if asked.
struct Run<'a, G: Game = Drift> {
    options: Options<G>,
    script: &'a str,
    ticks: u64,
    load: Option<std::path::PathBuf>,
    seed: Option<Seed>,
}

impl<G: Game> Run<'_, G> {
    fn hash(&self) -> Result<u64, String> {
        self.go(false).map(|(hash, _)| hash)
    }

    fn go(&self, save: bool) -> Result<(u64, std::path::PathBuf), String> {
        let (input, path) = (scratch("r.txt"), scratch("r.save"));
        std::fs::write(&input, self.script).unwrap();
        let command = exact_game_native::Command {
            input: Some(input),
            save: save.then(|| path.clone()),
            load: self.load.clone(),
            seed: self.seed,
            ..held(self.ticks)
        };
        let (mut world, drawn) = held::run(&self.options, &command)?;
        held::write(&command, &mut world, &drawn)?;
        Ok((drawn.hash, path))
    }
}

fn run(script: &str, ticks: u64) -> Run<'_> {
    Run {
        options: options(),
        script,
        ticks,
        load: None,
        seed: None,
    }
}

const CUT: u64 = 30;
const END: u64 = 60;

/// The hash at `END` of `before` run to `CUT` and saved, then loaded by a run of
/// `after`.
fn resumed(before: &str, after: &str, seed: Option<Seed>) -> Result<u64, String> {
    let (_, save) = run(before, CUT).go(true)?;
    Run {
        load: Some(save),
        seed,
        ..run(after, END - CUT)
    }
    .hash()
}

/// `before` to the cut and `after` from the load hash as `before` and `rest`
/// unbroken; `after` is `rest` under its held lines.
fn continues(before: &str, held: &str, rest: &str, seed: Option<Seed>) -> Check {
    let unbroken = run(&format!("{before}{rest}"), END).hash()?;
    let resumed = resumed(before, &format!("{held}{rest}"), seed)?;
    ensure!(
        resumed == unbroken,
        "after {before:?} and a load with {held:?}, tick {END} hashes {resumed:016x}; a run that never stopped hashes {unbroken:016x}"
    );
    Ok(())
}

fn key_held_to_the_end(seed: Option<Seed>) -> Check {
    continues("5 key KeyD down\n", "30 held key KeyD\n", "", seed)
}

#[test]
fn a_key_held_across_a_load_continues_as_an_unbroken_run() {
    key_held_to_the_end(None).unwrap();
}

#[cfg(debug_assertions)]
#[test]
fn seeded_a_run_that_ignores_its_held_lines_is_refused() {
    refused(
        key_held_to_the_end(Some(Seed::HeldLinesIgnored)),
        "never stopped",
    );
}

#[test]
fn a_load_with_no_held_lines_releases_what_the_save_holds() {
    let released = run("5 key KeyD down\n30 key KeyD up\n", END)
        .hash()
        .unwrap();
    let held = run("5 key KeyD down\n", END).hash().unwrap();
    assert_ne!(released, held, "the hold changes nothing");
    assert_eq!(resumed("5 key KeyD down\n", "", None).unwrap(), released);
}

#[test]
fn a_held_key_released_on_the_first_resumed_tick_is_released_once() {
    for key in ["KeyD", "Space"] {
        let before = format!("5 key {key} down\n");
        let (held, rest) = (
            format!("30 held key {key}\n"),
            format!("30 key {key} up\n40 key {key} down\n"),
        );
        continues(&before, &held, &rest, None).unwrap();
    }
}

#[test]
fn two_keys_of_one_action_held_at_the_load_release_as_they_did() {
    let before = "5 key KeyD down\n10 key ArrowRight down\n";
    let held = "30 held key KeyD\n30 held key ArrowRight\n";
    let rest = "35 key KeyD up\n45 key ArrowRight up\n";
    continues(before, held, rest, None).unwrap();
    // The release of a key no line lists is ignored, so the first release ends the hold.
    let listed = resumed(before, &format!("30 held key KeyD\n{rest}"), None).unwrap();
    let early = format!("{before}35 key KeyD up\n35 key ArrowRight up\n");
    assert_eq!(listed, run(&early, END).hash().unwrap());
}

#[test]
fn a_press_on_the_tick_before_the_load_is_not_pressed_again() {
    for key in ["Space", "KeyD"] {
        let before = format!("29 key {key} down\n");
        let held = format!("30 held key {key}\n");
        continues(&before, &held, &format!("50 key {key} up\n"), None).unwrap();
    }
}

#[test]
fn a_held_mouse_button_and_an_unbound_key_continue() {
    let before = "5 button MouseLeft down\n6 key KeyQ down\n";
    let held = "30 held button MouseLeft\n30 held key KeyQ\n";
    continues(before, held, "40 button MouseLeft up\n", None).unwrap();
}

#[test]
fn a_pad_joined_with_a_button_and_an_axis_held_continues() {
    let before =
        "2 pad 0 joined 0\n5 pad 0 button GamepadSouth down\n6 pad 0 axis GamepadLeftX 0.75\n";
    let held = "30 held pad 0 joined 0\n30 held pad 0 button GamepadSouth\n30 held pad 0 axis GamepadLeftX 0.75\n";
    let rest = "40 pad 0 button GamepadSouth up\n41 pad 0 button GamepadSouth down\n45 pad 0 axis GamepadLeftX 0\n50 pad 0 left\n";
    continues(before, held, rest, None).unwrap();
    // A pad the script does not join again is not there to press.
    let why = resumed(before, "41 pad 0 button GamepadSouth down\n", None).unwrap_err();
    assert!(why.contains("gamepad 0 is not joined"), "{why}");
}

/// Lantern Field, whose keeper a stick moves too, reads the axis each tick.
#[test]
fn a_held_axis_keeps_its_value_and_a_line_with_another_value_replaces_it() {
    let lantern = |script: &str, ticks, load: Option<&std::path::PathBuf>| {
        let mut options = lantern();
        let axis = exact_game_input::AxisConfig::new(0.0, 1.0).unwrap();
        let bindings = options.bindings.as_mut().unwrap();
        bindings
            .bind_axis(Player(0), "move", "GamepadLeftStick", axis)
            .unwrap();
        let run = Run {
            options,
            script,
            ticks,
            load: load.cloned(),
            seed: None,
        };
        run.go(load.is_none()).unwrap()
    };
    let before = "2 pad 0 joined 0\n6 pad 0 axis GamepadLeftX 0.75\n";
    let (unbroken, _) = lantern(before, END, None);
    let (_, save) = lantern(before, CUT, None);
    let resumed = |held: &str| lantern(held, END - CUT, Some(&save)).0;
    let held =
        |value: &str| format!("30 held pad 0 joined 0\n30 held pad 0 axis GamepadLeftX {value}\n");
    assert_eq!(resumed(&held("0.75")), unbroken);
    assert_ne!(resumed(&held("0.5")), unbroken);
    assert_ne!(resumed(""), unbroken);
}

/// A key of an axis of keys held across the load keeps the keeper moving. No
/// check covers such a key: its line sets the axis, as a key down does.
#[test]
fn a_key_of_an_axis_held_across_a_load_keeps_the_axis() {
    let lantern = |script: &str, ticks, load: Option<&std::path::PathBuf>| {
        let run = Run {
            options: lantern(),
            script,
            ticks,
            load: load.cloned(),
            seed: None,
        };
        run.go(load.is_none()).unwrap()
    };
    let before = "5 key KeyW down\n";
    let (_, save) = lantern(before, CUT, None);
    for rest in ["", "45 key KeyW up\n"] {
        let (unbroken, _) = lantern(&format!("{before}{rest}"), END, None);
        let resumed = |held: &str| lantern(&format!("{held}{rest}"), END - CUT, Some(&save)).0;
        assert_eq!(resumed("30 held key KeyW\n"), unbroken);
        assert_ne!(resumed(""), unbroken);
    }
    let pressed = lantern("0 key KeyW down\n", 4, None).0;
    let stated = lantern("0 held key KeyW\n", 4, None).0;
    assert_eq!(stated, pressed);
}

/// A run of `script` from a save of `before` is refused for `why`.
fn refuses(options: Options<Drift>, before: &str, script: &str, why: &[&str]) -> Check {
    refuses_seeded(options, before, script, why, None)
}

fn refuses_seeded(
    options: Options<Drift>,
    before: &str,
    script: &str,
    why: &[&str],
    seed: Option<Seed>,
) -> Check {
    let (_, save) = run(before, CUT).go(true)?;
    let run = Run {
        options,
        load: Some(save),
        seed,
        ..run(script, END - CUT)
    };
    match run.hash() {
        Ok(hash) => Err(format!("{script:?} was accepted and hashed {hash:016x}")),
        Err(error) => {
            for why in why {
                ensure!(
                    error.contains(why),
                    "{script:?} was refused otherwise: {error}"
                );
            }
            Ok(())
        }
    }
}

fn not_held(seed: Option<Seed>) -> Check {
    let why = [
        "script line 2",
        "key Space",
        "remove the line",
        "`30 key Space down`",
    ];
    let script = "30 held key KeyD\n30 held key Space\n";
    refuses_seeded(options(), "5 key KeyD down\n", script, &why, seed)?;
    let why = ["script line 1", "button MouseLeft"];
    refuses(options(), "", "30 held button MouseLeft\n", &why)?;
    let before = "2 pad 0 joined 0\n";
    let script = "30 held pad 0 joined 0\n30 held pad 0 button GamepadSouth\n";
    let why = ["script line 2", "`30 pad 0 button GamepadSouth down`"];
    refuses(options(), before, script, &why)
}

#[test]
fn a_held_line_the_loaded_world_does_not_hold_is_refused() {
    not_held(None).unwrap();
    // A world that loads nothing holds nothing.
    let why = run("0 held key KeyD\n", 4).hash().unwrap_err();
    assert!(
        why.contains("script line 1") && why.contains("key KeyD"),
        "{why}"
    );
}

#[cfg(debug_assertions)]
#[test]
fn seeded_a_held_line_that_presses_is_refused() {
    refused(not_held(Some(Seed::HeldLinesPhysical)), "was accepted");
}

#[test]
fn a_held_key_bound_to_another_action_since_the_save_is_refused() {
    let mut rebound = options();
    let mut bindings = exact_game_input::Bindings::new();
    for (action, key) in [("gust", "KeyD"), ("right", "ArrowRight")] {
        bindings.bind_action(Player(0), action, key).unwrap();
    }
    rebound.bindings = Some(bindings);
    let why = ["script line 1", "does not hold `key KeyD`"];
    refuses(rebound, "5 key KeyD down\n", "30 held key KeyD\n", &why).unwrap();
}

#[test]
fn a_misplaced_held_line_is_refused_with_its_line_and_fix() {
    let before = "5 key KeyD down\n";
    let why = ["script line 1", "tick 31", "starts at tick 30", "fix: "];
    refuses(options(), before, "31 held key KeyD\n", &why).unwrap();
    let why = ["script line 2", "held", "fix: write the held lines first"];
    let script = "30 key KeyA down\n30 held key KeyD\n";
    refuses(options(), before, script, &why).unwrap();
    for (held, why) in [
        ("30 held pad 0 button GamepadSouth\n", "joined <player>"),
        ("30 held pad 0 axis GamepadLeftX 0.5\n", "joined <player>"),
        ("30 held pad 0 joined 0\n30 held pad 0 joined 1\n", "join each pad once"),
        ("30 held pad 0 joined 0\n30 held pad 0 axis GamepadLeftX 0\n", "at zero holds nothing"),
        (
            "30 held pad 0 joined 0\n30 held pad 0 axis GamepadLeftX 0.5\n30 held pad 0 axis GamepadLeftX 0.75\n",
            "each axis once",
        ),
    ] {
        let script = format!("30 held key KeyD\n{held}");
        let line = format!("script line {}", script.lines().count());
        refuses(options(), before, &script, &[&line, "fix: ", why]).unwrap();
    }
    let mut unbound = options();
    unbound.bindings = None;
    let why = ["script line 1", "states no bindings", "fix: remove"];
    refuses(unbound, "", "30 held key KeyD\n", &why).unwrap();
}

#[test]
fn each_held_form_is_read_with_its_line_number() {
    let script = "# down at the load\n3 held key KeyD\n3 held button MouseLeft\n3 held pad 1 joined 0\n3 held pad 1 button GamepadSouth\n3 held pad 1 axis GamepadLeftX -0.5\n3 key KeyD up\n";
    let lines = held::script(script).unwrap();
    let controls = [
        Held::Key("KeyD".into()),
        Held::Button(PointerButton::Left),
        Held::Pad(1, Player(0)),
        Held::PadButton(1, GamepadButton::South),
        Held::PadAxis(1, GamepadAxis::LeftX, -0.5),
    ];
    for (at, control) in controls.into_iter().enumerate() {
        let line = at + 2;
        assert_eq!(lines[at], (3, held::Line::Held { line, control }));
    }
    for refused in [
        "held",
        "held key",
        "held key KeyD down",
        "held button Mouse",
        "held pad 1 left",
        "held pad 1 axis GamepadLeftX far",
        "held pointer 1 2",
        "held lock granted",
    ] {
        let why = held::script(&format!("3 {refused}")).unwrap_err();
        assert!(
            why.contains("script line 1") && why.contains("held key <Code>"),
            "{why}"
        );
    }
}
