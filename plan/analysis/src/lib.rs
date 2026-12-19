//! Zero-kernel static plan scanners and capability tables (LLP 1230 D2).
//!
//! Strictly zero `exact-kernel`, zero `taffy`, and zero `exact-runner` dependencies.

#![forbid(unsafe_code)]

pub mod activity;
pub mod canvas_performance;
pub mod delivery;
pub mod device;
pub mod page;
pub mod row_deps;
pub mod rows;
pub mod surface_record;
pub mod tools;
pub mod viewport;
pub mod viewport_reads;

/// Maximum timer fires allowed in one advance step before refusing as a runaway loop.
pub const TIMER_FIRE_LIMIT: usize = 4096;

/// Reserved MIDI resource source and schema field names.
pub mod midi {
    /// Reserved resource source name.
    pub const SOURCE: &str = "exactMIDI";
    /// Top-level fields on `exactMIDI`.
    pub const FIELDS: &[&str] = &["state", "inputs", "outputs", "sent"];
    /// Fields on each MIDI port record.
    pub const PORT_FIELDS: &[&str] = &["id", "name", "manufacturer", "state"];
    /// Fields on each sent MIDI message record.
    pub const SENT_FIELDS: &[&str] = &["output", "data", "timeStamp"];
}

/// Reserved transport resource source and schema field names.
pub mod transport {
    /// Reserved resource source name.
    pub const SOURCE: &str = "exactTransport";
    /// Top-level fields on `exactTransport`.
    pub const FIELDS: &[&str] = &["state", "reason", "bpm", "anchorAt", "anchorBeat", "clock"];
}

pub use exact_plan::orientation;
use exact_plan::{Plan, TypeKind, Value};
use viewport::Viewport;

/// The press handler's router write-set fact for a node site, shared with web projection.
pub fn press_writes_router_at(plan: &exact_plan::Plan, site: exact_plan::NodesId) -> Option<bool> {
    let handler = plan
        .node(site)
        .handlers
        .iter()
        .map(|h| plan.handler(h))
        .find(|h| h.event == exact_plan::EventKind::Press)?;
    Some(plan.router.is_some_and(|slot| {
        plan.action(handler.action)
            .writes
            .iter()
            .any(|w| plan.write(w).slot == slot)
    }))
}

/// Whether any `Press` handler in `plan` writes to the plan's router slot.
pub fn press_writes_router(plan: &exact_plan::Plan) -> bool {
    let Some(router) = plan.router else {
        return false;
    };
    plan.handlers.iter().any(|handler| {
        handler.event == exact_plan::EventKind::Press
            && plan
                .action(handler.action)
                .writes
                .iter()
                .any(|w| plan.write(w).slot == router)
    })
}

/// `ty`'s zero (LLP 1054.000.002 D1): `0`, `""`, `false`, `()`, `none`, `[]`,
/// and a record's fields' zeros in order.
pub fn type_zero(plan: &exact_plan::Plan, ty: exact_plan::TypesId) -> Option<exact_plan::Value> {
    let row = plan.types.get(ty.0 as usize)?;
    Some(match row.kind {
        TypeKind::Number => Value::Number(0.0),
        TypeKind::String => Value::str(
            row.fields
                .iter()
                .next()
                .map_or("", |f| plan.str(plan.field(f).name)),
        ),
        TypeKind::Bool => Value::Bool(false),
        TypeKind::Unit => Value::Unit,
        TypeKind::Option => Value::NONE,
        TypeKind::List => Value::list(Vec::new()),
        TypeKind::Record => Value::record(
            plan.fields
                .get(row.fields.start as usize..(row.fields.start + row.fields.len) as usize)?
                .iter()
                .map(|f| type_zero(plan, f.ty))
                .collect::<Option<Vec<_>>>()?,
        ),
    })
}

/// The declared stand-in, or the type's zero while an ordinary source waits.
pub fn resource_placeholder(
    plan: &exact_plan::Plan,
    row: &exact_plan::ResourcesRow,
    resources: &[Option<exact_plan::Value>],
    placeholder_row: bool,
) -> Option<exact_plan::Value> {
    match row.placeholder {
        Some(p) => resources.get(p.0 as usize).and_then(|v| v.clone()),
        None if row.placeholder_value.len > 0 => {
            exact_plan::Value::from_bytes(plan.bytes(row.placeholder_value)).ok()
        }
        None if placeholder_row => None,
        // The publication target is known before activation. Other page
        // facts keep their type zeros until the host supplies them.
        None if row.gate.is_empty() && plan.reads_platform(row) => {
            let fields = plan.type_(row.ty).fields.iter().map(|id| {
                let field = plan.field(id);
                match plan.str(field.name) {
                    "platform" => {
                        let value = Value::str(plan.page_platform(page::Platform::Web));
                        value.conforms(plan, field.ty).then_some(value)
                    }
                    _ => type_zero(plan, field.ty),
                }
            });
            fields.collect::<Option<Vec<_>>>().map(Value::record)
        }
        None => type_zero(plan, row.ty),
    }
}

/// Build the initial resource values and placeholder flags for a static SSR snapshot.
pub fn static_resources(plan: &Plan) -> Result<(Vec<Option<Value>>, Vec<bool>), String> {
    let mut values = Vec::with_capacity(plan.resources.len());
    let mut is_placeholder = Vec::with_capacity(plan.resources.len());
    let viewport = Viewport::default();
    for row in &plan.resources {
        let initial = (plan.str(row.source) == viewport::SOURCE)
            .then(|| viewport_record(plan, row.ty, viewport))
            .flatten()
            .or_else(|| {
                (row.initial.len != 0)
                    .then(|| Value::from_bytes(plan.bytes(row.initial)).ok())
                    .flatten()
            });
        if let Some(val) = initial {
            values.push(Some(val));
            is_placeholder.push(false);
        } else {
            let placeholder = resource_placeholder(plan, row, &values, false);
            if placeholder.is_none()
                && plan.reads_platform(row)
                && row.gate.is_empty()
                && row.placeholder.is_none()
                && row.placeholder_value.len == 0
            {
                return Err(format!(
                    "Include {:?} in the enum for {}.platform or declare the field as a string",
                    plan.page_platform(page::Platform::Web),
                    plan.str(row.name)
                ));
            }
            is_placeholder.push(placeholder.is_some());
            values.push(placeholder);
        }
    }
    Ok((values, is_placeholder))
}

fn viewport_record(plan: &Plan, ty: exact_plan::TypesId, viewport: Viewport) -> Option<Value> {
    let row = plan.type_(ty);
    if row.kind != TypeKind::Record {
        return None;
    }
    let mut fields = Vec::with_capacity(row.fields.len as usize);
    for field in row.fields.iter().map(|id| plan.field(id)) {
        fields.push(match plan.str(field.name) {
            "safeAreaTop" | "safeAreaRight" | "safeAreaBottom" | "safeAreaLeft" => {
                Value::Number(0.0)
            }
            "segments" => Value::list(Vec::new()),
            "gpuTier" => Value::str("none"),
            "accessibilityTextSize" if plan.type_(field.ty).kind == TypeKind::Bool => {
                Value::Bool(false)
            }
            "accessibilityTextSize" => Value::Number(1.0),
            other => viewport.field(other)?,
        });
    }
    Some(Value::record(fields))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_plan_has_no_press_router_writes() {
        assert!(!press_writes_router(&exact_plan::Plan::default()));
        assert_eq!(TIMER_FIRE_LIMIT, 4096);
    }

    #[test]
    fn seeded_oversize_surface_record_message_names_limit() {
        let msg = surface_record::oversize(surface_record::MAX_BYTES + 1);
        assert!(msg.contains("16 MiB"), "{msg}");
    }
}
