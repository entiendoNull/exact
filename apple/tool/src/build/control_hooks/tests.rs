use super::*;

#[test]
fn only_content_sizing_selects_the_growing_editor() {
    for enabled in [false, true] {
        let mut hooks = String::new();
        SwiftHooks {
            field: true,
            textarea: true,
            growing_textarea: enabled,
            ..SwiftHooks::default()
        }
        .emit(&mut hooks);
        assert_eq!(hooks.contains("GrowingTextArea.self"), enabled);
    }
}

#[test]
fn markdown_menu_links_only_for_source_editors() {
    for (props, expected) in [
        ("", false),
        (r#" markup="none" bind=body"#, false),
        (r#" markup="markdown" bind=body readonly=true"#, false),
        (r#" markup="markdown" value="Preview""#, false),
        (
            " markup=\"markdown\" readonly=true\n      textarea bind=body aria-label=\"Plain\"",
            false,
        ),
        (r#" markup="markdown" bind=body disabled=true"#, false),
        (r#" markup="markdown" bind=body inert=true"#, false),
        (r#" markup="markdown" bind=body"#, true),
        (r#" markup="markdown" readonly=false"#, true),
        (r#" markup="markdown" readonly=styled bind=body"#, true),
        (r#" markup=(styled ? "markdown" : "none") bind=body"#, true),
    ] {
        let plan = contract::compile(&format!(
            "component App\n  state styled = true\n  state body = \"\"\n  view\n    column\n      textarea aria-label=\"Body\"{props}\n"
        ))
        .unwrap();
        let textarea = crate::selection::textarea(&plan);
        let selected = markdown_source(&plan, textarea, false);
        assert!(markdown_source(&plan, textarea, true));
        assert!(!markdown_source(&plan, false, true));
        let (mut sources, mut header) = (Vec::new(), String::new());
        link_markdown(selected, &mut sources, &mut header);
        for file in ["MarkdownMenu.swift", "MarkdownEdit.swift"] {
            assert_eq!(
                sources.iter().any(|p| p.ends_with(file)),
                expected,
                "{props}"
            );
        }
        assert_eq!(header.contains("exact_mac_markdown("), expected);
    }
}

#[test]
fn markdown_menu_survives_core_registration() {
    use crate::build::{
        core_product::{Own, Selected},
        BuildAction,
    };

    let plan = contract::compile(
        "component App\n  state body = \"\"\n  view\n    textarea bind=body markup=\"markdown\" aria-label=\"Note\"\n",
    ).unwrap();
    for product in [Own::Core, Own::Tier2, Own::DynamicCore] {
        let mut header = String::from("catalogue");
        Selected::of(&BuildAction::LinkOwn(product))
            .register(
                &plan,
                None,
                false,
                false,
                true,
                false,
                &mut header,
                &mut String::new(),
            )
            .unwrap();
        link_markdown(
            markdown_source(&plan, crate::selection::textarea(&plan), false),
            &mut Vec::new(),
            &mut header,
        );
        assert!(!header.contains("catalogue"));
        for name in ["exact_mac_markdown(", "exact_mac_markdown_free("] {
            assert_eq!(header.matches(name).count(), 1, "{name} in {header}");
        }
    }
}
