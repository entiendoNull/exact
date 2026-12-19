use super::{literal_string, native};
use exact_plan::{BindingKind, Code, EventKind, NodesRow, Plan};
use exact_schema::{NodeType, PropId};

/// Whether this Apple product needs date or time input.
pub fn date_picker(plan: &Plan, canvas: bool, all_controls: bool) -> bool {
    DatePickers::select(plan, canvas, all_controls).any()
}

#[derive(Clone, Copy, Default)]
pub(crate) struct DatePickers {
    pub day: bool,
    pub time: bool,
}

impl DatePickers {
    pub fn select(plan: &Plan, canvas: bool, all: bool) -> Self {
        Self {
            day: !canvas && (all || native(plan, "Date")),
            time: !canvas && (all || native(plan, "Time")),
        }
    }
    pub fn any(self) -> bool {
        self.day || self.time
    }
}

pub(crate) fn field_insets(plan: &Plan) -> bool {
    content_insets(plan, NodeType::TextInput)
}

pub(super) fn content_insets(plan: &Plan, kind: NodeType) -> bool {
    use exact_schema::StyleId::*;
    let edges = [
        PaddingTop,
        PaddingRight,
        PaddingBottom,
        PaddingLeft,
        BorderWidthTop,
        BorderWidthRight,
        BorderWidthBottom,
        BorderWidthLeft,
    ];
    plan.nodes
        .iter()
        .filter(|n| n.node_type == kind as u8)
        .flat_map(|n| n.bindings.iter())
        .any(|id| {
            let b = plan.binding(id);
            b.kind == BindingKind::Style && edges.iter().any(|&edge| edge as u16 == b.id)
        })
}

fn fields(plan: &Plan) -> impl Iterator<Item = NodesRow> + '_ {
    plan.nodes
        .iter()
        .filter(|n| n.node_type == NodeType::TextInput as u8)
}

fn values<'a>(plan: &'a Plan, node: &NodesRow, prop: PropId) -> impl Iterator<Item = Code> + 'a {
    node.bindings.iter().filter_map(move |id| {
        let b = plan.binding(id);
        (b.kind == BindingKind::Prop && b.id == prop as u16).then_some(b.expr)
    })
}

/// Whether the plan contains any multiline `textarea` (`NodeType::TextInput` with
/// `PropId::SemanticTag == "textarea"`, or dynamic `SemanticTag` on a `TextInput`).
/// Selects `apple/swift/TextArea.swift` via `Links.swift` (`LLP 1245.000` S2, `P9`: 0 B in
/// `apps/hello`, `apps/shop`, `apps/caltrain`, and single-line-only apps).
pub fn textarea(plan: &Plan) -> bool {
    fields(plan).any(|node| {
        values(plan, &node, PropId::SemanticTag).any(|expr| {
            literal_string(plan, expr).is_none_or(|value| value.eq_ignore_ascii_case("textarea"))
        })
    })
}

fn markdown_fields(plan: &Plan) -> impl Iterator<Item = NodesRow> + '_ {
    fields(plan).filter(|node| {
        values(plan, node, PropId::Markup).any(|expr| literal_string(plan, expr) != Some("none"))
    })
}

/// AppKit also styles read-only previews.
pub fn markdown_editor(plan: &Plan) -> bool {
    markdown_fields(plan).next().is_some()
}

pub(crate) fn markdown_menu(plan: &Plan) -> bool {
    use exact_plan::Opcode::{Bool, Not, Return};
    markdown_fields(plan).any(|node| {
        let value = |prop| {
            values(plan, &node, prop)
                .next()
                .map(|code| plan.read_code_at(code).0)
        };
        if [PropId::Disabled, PropId::Inert]
            .into_iter()
            .any(|prop| value(prop).is_some_and(|code| code == [Bool as u8, 1, Return as u8]))
        {
            return false;
        }
        // Contract lowers readonly to editable = !readonly.
        if let Some(code) = value(PropId::Editable) {
            return code != [Bool as u8, 1, Not as u8, Return as u8]
                && code != [Bool as u8, 0, Return as u8];
        }
        handles(plan, &node, EventKind::Input) || handles(plan, &node, EventKind::Change)
    })
}

pub fn growing_textarea(plan: &Plan) -> bool {
    plan.bindings.iter().any(|b| {
        b.kind == BindingKind::Style
            && b.id == exact_schema::StyleId::FieldSizing as u16
            && literal_string(plan, b.expr) == Some("content")
    })
}

/// A field with a value and only an input handler already uses the ordinary editor.
pub(crate) fn field_policy(plan: &Plan) -> bool {
    if focus_listener(plan, EventKind::Focus) || focus_listener(plan, EventKind::Blur) {
        return fields(plan).next().is_some();
    }
    fields(plan).any(|node| {
        let mut handlers = node.handlers.iter();
        values(plan, &node, PropId::Value).next().is_none()
            || values(plan, &node, PropId::Editable).next().is_some()
            || may_be_secure(plan, &node)
            || !matches!((handlers.next(), handlers.next()),
                (Some(id), None) if plan.handler(id).event == EventKind::Input)
    })
}

fn may_be_secure(plan: &Plan, node: &NodesRow) -> bool {
    values(plan, node, PropId::Type).any(|expr| {
        literal_string(plan, expr).is_none_or(|value| value.eq_ignore_ascii_case("password"))
    })
}

pub(crate) fn secure_field_text(plan: &Plan) -> bool {
    fields(plan).any(|node| may_be_secure(plan, &node))
}

fn focus_listener(plan: &Plan, event: EventKind) -> bool {
    use exact_plan::EventKind::{Blur, Focus, Focusin, Focusout};
    let observer = match event {
        Focus => Focusin,
        Blur => Focusout,
        _ => return false,
    };
    plan.handlers.iter().any(|h| h.event == observer)
}

fn handles(plan: &Plan, node: &NodesRow, event: EventKind) -> bool {
    node.handlers
        .iter()
        .any(|id| plan.handler(id).event == event)
}

/// The scene selects individual fields once the containing groups are mounted.
pub(crate) fn field_handles(plan: &Plan, event: EventKind) -> bool {
    let observed = focus_listener(plan, event);
    fields(plan).any(|node| observed || handles(plan, &node, event))
}

pub(crate) fn field_submit(plan: &Plan) -> bool {
    field_handles(plan, EventKind::Submit)
}

pub(crate) fn field_completion(plan: &Plan) -> bool {
    fields(plan).any(|node| {
        handles(plan, &node, EventKind::Input) && handles(plan, &node, EventKind::Change)
    })
}
