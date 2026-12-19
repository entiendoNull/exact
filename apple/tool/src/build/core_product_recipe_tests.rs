use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn recipe(
    directory: &str,
    target: &str,
    development: bool,
    catalogue: &str,
    piece: &str,
    images: bool,
    tier2: bool,
    links: Option<&str>,
) -> Vec<String> {
    recipe_with_options(
        directory,
        target,
        development,
        catalogue,
        piece,
        images,
        false,
        tier2,
        false,
        false,
        false,
        links,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn recipe_with_options(
    directory: &str,
    target: &str,
    development: bool,
    catalogue: &str,
    piece: &str,
    images: bool,
    worlds: bool,
    tier2: bool,
    gestures: bool,
    ibex_carrier: bool,
    tier2_stress_lab: bool,
    links: Option<&str>,
) -> Vec<String> {
    let mut selected = Selected::of(&BuildAction::LinkOwn(if tier2 {
        Own::Tier2
    } else {
        Own::Core
    }));
    selected.images = images;
    selected.worlds = worlds;
    selected.gestures = gestures;
    selected.ibex_carrier = ibex_carrier;
    selected.stress_lab = tier2_stress_lab;
    let plan = selected.ios_plan(development, (catalogue, target, piece), false);
    core_archive_recipe(directory, &plan, links).unwrap()
}

#[test]
fn only_a_fixed_literal_uses_the_text_session() {
    use exact_core_plan::TEXT_ROOT_TABLES;
    use exact_plan::{table_id, Plan, PlanError};
    let literal = contract::compile("component App:\n  view:\n    text \"Other text\"\n").unwrap();
    assert!(Plan::decode_admitted::<TEXT_ROOT_TABLES>(&literal.encode()).is_ok());
    let mut extra = literal.clone();
    extra.add_hatch("badge", Plan::hatch_platform_bit("web"));
    assert!(matches!(
        Plan::decode_admitted::<TEXT_ROOT_TABLES>(&extra.encode()),
        Err(PlanError::UnadmittedTable {
            id: table_id::HATCHES,
            ..
        })
    ));
    let boxes = contract::compile("component App:\n  view:\n    box:\n      text \"Other text\"\n")
        .unwrap();
    for (plan, development, updates, expected) in [
        (&literal, false, false, "session"),
        (&extra, false, false, "transport"),
        (&literal, true, false, "transport"),
        (&literal, false, true, "transport"),
        (&boxes, false, false, "transport"),
    ] {
        let mut selected = Selected::for_build(&BuildAction::Link, development);
        selected.delivery_check = updates;
        let piece = selected.base_session(plan);
        let (_, registry) = register(
            &mut selected,
            plan,
            false,
            false,
            false,
            ("header", "registry"),
        );
        let archive = selected
            .archive(
                Path::new("/out"),
                Options {
                    development,
                    ..Options::release(false)
                },
                Path::new("/catalogue"),
                ("rust", "aarch64-apple-ios", piece),
                false,
            )
            .unwrap();
        assert!(archive.ends_with(format!("libexact_apple_{expected}.a")));
        assert_eq!(registry.contains(OPENS), expected == "session");
        assert_eq!(registry.contains("fixedTextRoot"), expected == "session");
    }
}
