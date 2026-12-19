use super::*;

/// A host paints a border by the core's resolved row: a side in a written colour paints
/// its exact width and colours, a side the core leaves to a role is the scene's text
/// colour role beside the paint (refused where a platform carries no role), and a box
/// with no painted side and no selected paint paints nothing.
#[test]
fn a_border_paints_the_cores_side_and_its_role() {
    let style = ComputedStyle::default();
    let mut sides = exact_scene::Sides::default();
    let mut border = BorderPaint::default();
    border.widths[3] = 1.001f32.to_bits();
    border.colours[3] = (0x336699ff, 0x112233ff);
    let painted = paint::<true>(&mut sides, 7, border, &style, None, false, false);
    let painted = painted.unwrap().unwrap();
    let left = (painted.left, painted.left_light, painted.left_dark);
    assert_eq!((painted.node, left), (7, (1.001, 0x336699ff, 0x112233ff)));
    border.roles = 1 << 3;
    let role = paint::<true>(&mut sides, 7, border, &style, None, false, false);
    #[cfg(any(target_os = "ios", exact_no_scene_colours))]
    assert_eq!(
        role.err().as_deref(),
        Some("border needs a scene colour role")
    );
    #[cfg(not(any(target_os = "ios", exact_no_scene_colours)))]
    {
        use exact_scene::{ColourRole, ColourRoles, Side};
        assert_eq!(role.unwrap().map(|p| p.left), Some(1.001));
        let roles = ColourRoles::of(&sides).get(&7).map(|(r, _)| r.left);
        assert_eq!(roles, Some(ColourRole::CanvasText));
    }
    let none = paint::<true>(
        &mut sides,
        7,
        BorderPaint::default(),
        &style,
        None,
        false,
        false,
    );
    assert!(none.unwrap().is_none());
}

/// The row marks an accent pair only where that pair is the colour painted: not on a
/// side without a width, not on an inset side the scene shades, and never for the same
/// pair selected as a literal.
#[cfg(exact_native)]
#[test]
fn an_accent_pair_marks_only_the_colours_it_paints() {
    let pair = [0x0088ffff, 0x0091ffff];
    let mut border = BorderPaint::default();
    border.widths[0] = 2f32.to_bits();
    border.widths[2] = 2f32.to_bits();
    let mut style = ComputedStyle::default();
    style.border_style[2] = 3;
    let mut selected = PaintInputs {
        background: pair,
        borders: [Some(pair); 4],
        accent: 0b11111,
        ..PaintInputs::default()
    };
    let mut sides = exact_scene::Sides::default();
    let mut row = |selected: &PaintInputs| {
        paint::<true>(&mut sides, 7, border, &style, Some(selected), false, false)
            .unwrap()
            .unwrap()
    };
    let accent = row(&selected);
    assert_eq!(accent.accent, 0b00011);
    assert_eq!([accent.top_light, accent.top_dark], pair);
    selected.accent = 0;
    let literal = row(&selected);
    assert_eq!(literal.accent, 0);
    assert_eq!([literal.background_light, literal.background_dark], pair);
    assert_eq!([literal.top_light, literal.top_dark], pair);
}

#[cfg(exact_native)]
#[test]
fn an_accent_role_marks_its_paint_and_the_same_literal_pair_does_not() {
    use crate::failure_tests::{test_host, Host, Op};
    use crate::{CoreEngine, DEFAULT_VIEWPORT};
    use exact_core_plan::StyleColumn;
    use exact_engine_api::Engine;
    use exact_scene::Paint;

    let border = r#"border-width=2 border-style="solid""#;
    let plan = contract::compile(&format!(
        r##"component App:
  view:
    column:
      view testId="role" width=80 height=40 background-color="AccentColor" {border} border-color="AccentColor"
      view testId="fill" width=80 height=40 background-color="AccentColor" {border} border-color="#112233"
      view testId="literal" width=80 height=40 background-color="light-dark(#0088ff, #0091ff)" {border} border-color="#0088ff"
"##
    ))
    .unwrap();
    let mut inputs = test_host(DEFAULT_VIEWPORT);
    inputs.column = StyleColumn::Ios;
    let mut host = Host {
        engine: CoreEngine::new(plan, 7, inputs).unwrap(),
        scene: Default::default(),
        last: None,
    };
    host.engine.open("/").unwrap();
    host.apply(&Op::Present);
    let mut paint = |name: &str| {
        let id = host.node(name);
        host.scene.row::<Paint>(id).unwrap().0
    };
    let (role, fill, literal) = (paint("role"), paint("fill"), paint("literal"));
    assert_eq!((role.accent, fill.accent, literal.accent), (0b11111, 1, 0));
    assert_eq!(
        (literal.background_light, literal.background_dark),
        (role.background_light, role.background_dark)
    );
    assert_eq!(literal.top_light, role.top_light);
}
