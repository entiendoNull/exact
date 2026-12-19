use super::*;
use exact_engine_api::InsetViewport;

#[test]
fn viewport_edges_follow_the_plain_inset_report_at_a_fixed_size() {
    let plan = compile(
        r#"type Viewport = { safeAreaTop: number, safeAreaRight: number, safeAreaBottom: number, safeAreaLeft: number }
component App:
  resource vp = exactViewport() as shape Viewport
  view:
    text `${vp.safeAreaTop},${vp.safeAreaRight},${vp.safeAreaBottom},${vp.safeAreaLeft}` testId="edges"
"#,
    );
    let sample = sample_at(951., 669.);
    let mut engine = CoreEngine::new(&plan, 1, host(sample.viewport())).unwrap();
    let safe = SafeAreaInsets {
        top: 0.,
        right: 84.,
        bottom: 34.,
        left: 0.,
    };
    assert_eq!(
        engine.resize_with_insets(sample.viewport(), safe),
        Verdict::Accepted
    );
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(node_text(&mut engine, &scene, "edges"), "0,84,34,0");
    for (next, expected) in [
        (
            SafeAreaInsets {
                bottom: 55.,
                ..safe
            },
            "0,84,55,0",
        ),
        (
            SafeAreaInsets {
                top: 11.,
                right: 0.,
                bottom: 34.,
                left: 84.,
            },
            "11,0,34,84",
        ),
        (
            SafeAreaInsets {
                bottom: 34.125,
                ..safe
            },
            "0,84,34.125,0",
        ),
        (SafeAreaInsets::default(), "0,0,0,0"),
    ] {
        assert_eq!(
            engine.resize_with_insets(sample.viewport(), next),
            Verdict::Accepted
        );
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(node_text(&mut engine, &scene, "edges"), expected);
        assert_eq!(
            engine.resize_with_insets(sample.viewport(), next),
            Verdict::Idle
        );
    }
}

#[test]
fn viewport_edges_keep_native_precision_across_open() {
    let plan = compile(
        r#"
type Viewport = { safeAreaBottom: number }
component App:
  resource vp = exactViewport() as shape Viewport
  view:
    text (vp.safeAreaBottom > 34.332 ? "raw" : "rounded") testId="precision"
"#,
    );
    let sample = sample_at(951., 669.);
    let mut engine = CoreEngine::new(&plan, 1, host(sample.viewport())).unwrap();
    let safe = SafeAreaInsets {
        bottom: 34. + 1. / 3.,
        ..Default::default()
    };
    engine.resize_with_insets(sample.viewport(), safe);
    assert_eq!(engine.viewport_sample().safe_area.bottom, safe.bottom);
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(node_text(&mut engine, &scene, "precision"), "raw");
    assert_eq!(
        engine.resize_with_insets(sample.viewport(), safe),
        Verdict::Idle
    );
}

#[test]
fn viewport_edges_leave_a_width_only_reader_idle() {
    let plan = compile(
        r#"
type Window = { width: number }
component App:
  resource vp = exactViewport() as shape Window
  view:
    text vp.width.toString() testId="width"
"#,
    );
    let viewport = sample_at(951., 669.).viewport();
    let mut engine = CoreEngine::new(&plan, 1, host(viewport)).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    let safe = SafeAreaInsets {
        bottom: 34.,
        ..Default::default()
    };
    assert_eq!(engine.resize_with_insets(viewport, safe), Verdict::Idle);
    assert!(engine.take_revision().unwrap().is_none());
    assert_eq!(engine.viewport_sample().safe_area, safe);
}

#[test]
fn preferences_change_without_a_resize_and_survive_geometry_only_updates() {
    let plan = compile(
        r#"
type Prefs = {
  prefersColorScheme: string,
  prefersReducedMotion: bool,
  prefersReducedTransparency: bool,
  prefersContrast: string,
}
component App:
  resource p = exactViewport() as shape Prefs
  view:
    text `${p.prefersColorScheme}:${p.prefersReducedMotion}:${p.prefersReducedTransparency}:${p.prefersContrast}` testId="facts"
"#,
    );
    let mut sample = sample_at(390., 844.);
    let mut engine = CoreEngine::new(&plan, 1, host(sample.viewport())).unwrap();
    // The host samples preferences before the first revision.
    sample.preferences = 16 | 1;
    assert_eq!(engine.resize_with_sample(sample), Verdict::Accepted);
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(
        node_text(&mut engine, &scene, "facts"),
        "dark:true:false:no-preference"
    );
    assert_eq!(engine.resize_with_sample(sample), Verdict::Idle);
    for (bits, expected) in [
        (2 | 4, "light:false:true:more"),
        (16 | 8, "dark:false:false:less"),
        (1 | 2 | 4 | 8, "light:true:true:custom"),
        (0, "light:false:false:no-preference"),
    ] {
        sample.preferences = bits;
        assert_eq!(engine.resize_with_sample(sample), Verdict::Accepted);
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(node_text(&mut engine, &scene, "facts"), expected);
        assert_eq!(engine.viewport_sample(), sample);
        assert_eq!(engine.resize_with_sample(sample), Verdict::Idle);
        sample.safe_area.top += 1.;
        let _ = engine.resize_with_insets(sample.viewport(), sample.safe_area);
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(node_text(&mut engine, &scene, "facts"), expected);
        assert_eq!(engine.viewport_sample().preferences, bits);
    }
}

#[test]
fn arrangement_availability_follows_the_linked_host_across_preference_changes() {
    let plan = compile(
        r#"
type Viewport = { arrangementAvailable: bool, prefersReducedMotion: bool }
component App:
  resource p = exactViewport() as shape Viewport
  view:
    text `${p.arrangementAvailable}:${p.prefersReducedMotion}` testId="available"
"#,
    );
    let mut sample = sample_at(951., 669.);
    let mut engine = CoreEngine::new(&plan, 1, host(sample.viewport())).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    for (bits, expected) in [
        (0, "false:false"),
        (1 << 31, "true:false"),
        (1 << 31 | 1, "true:true"),
        (1, "false:true"),
    ] {
        sample.preferences = bits;
        let _ = engine.resize_with_sample(sample);
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(node_text(&mut engine, &scene, "available"), expected);
        assert_eq!(engine.resize_with_sample(sample), Verdict::Idle);
    }
}

#[test]
fn screen_reader_tracks_host_changes_without_a_resize() {
    let plan = compile(
        r#"
type Prefs = { screenReader: string }
component App:
  resource p = exactViewport() as shape Prefs
  view:
    text p.screenReader testId="reader"
"#,
    );
    let mut sample = sample_at(390., 844.);
    let mut engine = CoreEngine::new(&plan, 1, host(sample.viewport())).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(node_text(&mut engine, &scene, "reader"), "unknown");
    for (bits, expected) in [(1 << 17, "off"), (3 << 17, "on"), (1 << 17, "off")] {
        sample.preferences = bits;
        assert_eq!(engine.resize_with_sample(sample), Verdict::Accepted);
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(node_text(&mut engine, &scene, "reader"), expected);
        assert_eq!(engine.resize_with_sample(sample), Verdict::Idle);
    }
}

fn check_platform(plan: &Plan, column: exact_core_plan::StyleColumn, target: &str) {
    let mut inputs = host(sample_at(390., 844.).viewport());
    inputs.column = column;
    let mut engine = CoreEngine::new(plan, 1, inputs).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(node_text(&mut engine, &scene, "platform"), target);
}

#[test]
fn page_platform_uses_the_publication_target_on_the_first_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.contract");
    std::fs::write(
        &path,
        r#"
type Page = { platform: string }
component App:
  resource page = exactPage() as shape Page
  view:
    text page.platform testId="platform"
"#,
    )
    .unwrap();
    use exact_core_plan::StyleColumn;
    let plan = contract::compile_path(&path).unwrap();
    let portable = plan.encode();
    let mut session = contract::CompileSession::new();
    for target in ["ios", "android", "web", "macos", "linux", "windows"] {
        let contract::PortCompiled::Ordinary(plan, _) = session
            .compile_path_ported_for_target(&path, target)
            .unwrap()
        else {
            unreachable!()
        };
        assert_eq!(plan.encode(), portable);
        #[cfg(feature = "ssr")]
        {
            let snapshot = exact_core_engine::project_static_snapshot(&plan, &[]).unwrap();
            let value = exact_plan::Value::record(vec![exact_plan::Value::str(target)]);
            assert_eq!(snapshot.resource("page"), Some(&value));
        }
        check_platform(&plan.redecode().unwrap(), StyleColumn::Web, target);
    }
    check_platform(&plan, StyleColumn::Ios, "ios");
    check_platform(&plan, StyleColumn::Material, "android");
}

const MOBILE_PAGE: &str = r#"enum Platform = *"android" | "ios"
type Page = { platform: Platform }
component App:
  resource page = exactPage() as shape Page
  view:
    text page.platform testId="platform"
"#;

#[test]
fn page_platform_is_selected_before_mobile_enum_admission() {
    use exact_core_plan::StyleColumn;
    let plan = compile(MOBILE_PAGE);
    check_platform(&plan, StyleColumn::Ios, "ios");
    check_platform(&plan, StyleColumn::Material, "android");
}

#[cfg(feature = "ssr")]
#[test]
fn static_snapshot_refuses_a_page_platform_outside_its_enum() {
    let plan = compile(MOBILE_PAGE);
    let result = exact_core_engine::project_static_snapshot(&plan, &[]);
    assert!(result.is_err_and(|why| why.contains("\"web\"") && why.contains("page.platform")));
}

#[test]
fn unread_page_platform_keeps_host_admission() {
    let plan = compile(
        r#"enum Platform = *"web" | "android"
type Page = { platform: Platform, onLine: bool }
component App:
  resource page = exactPage() as shape Page
  view:
    text (page.onLine ? "Online" : "Offline")
"#,
    );
    use exact_plan::page::Platform;
    let mut inputs = host(sample_at(390., 844.).viewport());
    inputs.column = exact_core_plan::StyleColumn::Material;
    assert_eq!(
        CoreEngine::new(plan, 1, inputs).is_ok(),
        matches!(Platform::HOST, Platform::Android | Platform::Web)
    );
}
