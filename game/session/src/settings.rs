//! Player-owned settings kept outside the world, its save and its hash.
use crate::{refusal, Bindings, Refusal, Session};
use exact_game_core::Player;
use exact_game_input::BindingError;

/// The header before the version byte: 1, or 2 when unbound targets follow the volumes.
const MAGIC: &[u8; 8] = b"EXACT3PS";

/// A player and the name of an action or axis.
pub(crate) type Target = (Player, String);

fn targets(bindings: &Bindings) -> Vec<Target> {
    let mut targets = vec![];
    bindings.each(|player, name, _, _| targets.push((player, name.to_owned())));
    targets
}

/// Whether `Bindings` takes `name` for a target. A table is asked because the
/// rule is its own.
fn named(name: &str) -> bool {
    Bindings::new()
        .bind_action(Player(0), name, "Space")
        .is_ok()
}

/// A bus volume in thousandths, independent of simulation state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    pub bus: u64,
    pub level: u16,
}

/// A player's whole bindings table, the targets the player removed from it and
/// the bus volumes, restored before the first tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerSettings {
    bindings: Option<Bindings>,
    volumes: Vec<Volume>,
    // Sorted and distinct, and none is in `bindings`.
    unbound: Vec<Target>,
}

impl PlayerSettings {
    pub fn new(bindings: Option<Bindings>) -> Self {
        Self {
            bindings,
            ..Self::default()
        }
    }

    pub fn bindings(&self) -> Option<&Bindings> {
        self.bindings.as_ref()
    }

    pub fn volumes(&self) -> &[Volume] {
        &self.volumes
    }

    pub fn set_volume(&mut self, bus: u64, level: u16) -> Result<(), Refusal> {
        if level > 1000 {
            return Err(refusal::volume_invalid(bus, level));
        }
        let at = self.volumes.partition_point(|old| old.bus < bus);
        if self.volumes.get(at).is_some_and(|old| old.bus == bus) {
            self.volumes[at].level = level;
        } else {
            self.volumes.insert(at, Volume { bus, level });
        }
        Ok(())
    }

    /// Adds to the kept table what the game's `stated` table has gained since the
    /// kept table was written. A stated target the kept table has no row for, and
    /// the player did not remove, gets each of its stated rows whose controls the
    /// kept table leaves free. A target the kept table has keeps its rows as they
    /// are. Returns a line for each row left out, and for each target stated as
    /// an action and kept as an axis, or the reverse.
    pub fn add_stated(&mut self, stated: &Bindings) -> Vec<String> {
        let kept = self.bindings.get_or_insert_with(Bindings::new);
        let mut old = vec![];
        kept.each(|player, name, _, shaping| {
            old.push(((player, name.to_owned()), shaping.is_some()));
        });
        let mut left = vec![];
        stated.each(|player, name, controls, shaping| {
            let target = (player, name.to_owned());
            if let Some((_, axis)) = old.iter().find(|(old, _)| *old == target) {
                let kind = |axis| ["an action", "an axis"][usize::from(axis)];
                let line = format!(
                    "p{} `{name}` is stated as {} and kept as {}, so it is not added; fix: state it under a new name",
                    player.0,
                    kind(shaping.is_some()),
                    kind(*axis)
                );
                if shaping.is_some() != *axis && !left.contains(&line) {
                    left.push(line);
                }
                return;
            }
            if self.unbound.binary_search(&target).is_ok() {
                return;
            }
            let added = match (controls, shaping) {
                (&[up, down, left, right], Some(shaping)) => {
                    kept.bind_composite(player, name, [up, down, left, right], shaping)
                }
                (_, Some(shaping)) => kept.bind_axis(player, name, controls[0], shaping),
                (_, None) => kept.bind_action(player, name, controls[0]),
            };
            let why = match added.map(drop) {
                Ok(()) => return,
                Err(BindingError::Ambiguous(_, a, of_a, b, of_b)) => {
                    let (control, other) = if of_a == name { (b, of_b) } else { (a, of_a) };
                    format!("the kept bindings give `{control}` to `{other}`; fix: rebind `{other}` to free `{control}`, or state `{name}` on another control")
                }
                Err(error) => error.to_string(),
            };
            let controls = controls.join("/");
            left.push(format!(
                "p{} `{name}` is not bound to `{controls}`: {why}",
                player.0
            ));
        });
        left
    }

    pub fn encode(&self) -> Vec<u8> {
        let text = self.bindings.as_ref().map(Bindings::to_text);
        let binding = text.as_deref().unwrap_or("").as_bytes();
        let mut bytes =
            Vec::with_capacity(MAGIC.len() + 10 + binding.len() + self.volumes.len() * 10);
        bytes.extend_from_slice(MAGIC);
        bytes.push(1 + u8::from(!self.unbound.is_empty()));
        bytes.push(u8::from(text.is_some()));
        bytes.extend_from_slice(&(binding.len() as u32).to_le_bytes());
        bytes.extend_from_slice(binding);
        bytes.extend_from_slice(&(self.volumes.len() as u32).to_le_bytes());
        for volume in &self.volumes {
            bytes.extend_from_slice(&volume.bus.to_le_bytes());
            bytes.extend_from_slice(&volume.level.to_le_bytes());
        }
        if !self.unbound.is_empty() {
            bytes.extend_from_slice(&(self.unbound.len() as u32).to_le_bytes());
        }
        for (player, name) in &self.unbound {
            bytes.push(player.0);
            bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
            bytes.extend_from_slice(name.as_bytes());
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Refusal> {
        let bad = |why: &str| refusal::settings_invalid(why.into());
        let version = bytes.strip_prefix(MAGIC).and_then(|rest| rest.first());
        let Some(version @ 1..=2) = version else {
            return Err(bad("the header or version differs"));
        };
        let mut at = MAGIC.len() + 1;
        let take = |at: &mut usize, n: usize| -> Result<&[u8], Refusal> {
            let end = at.checked_add(n).ok_or_else(|| bad("a length overflows"))?;
            let found = bytes
                .get(*at..end)
                .ok_or_else(|| bad("the bytes end early"))?;
            *at = end;
            Ok(found)
        };
        let present = take(&mut at, 1)?[0];
        if present > 1 {
            return Err(bad("the bindings flag is neither zero nor one"));
        }
        let n = u32::from_le_bytes(take(&mut at, 4)?.try_into().unwrap()) as usize;
        let text =
            std::str::from_utf8(take(&mut at, n)?).map_err(|_| bad("bindings are not UTF-8"))?;
        let bindings = match present {
            0 if text.is_empty() => None,
            0 => return Err(bad("absent bindings have bytes")),
            _ => Some(Bindings::parse(text).map_err(|e| bad(&e.to_string()))?),
        };
        let count = u32::from_le_bytes(take(&mut at, 4)?.try_into().unwrap()) as usize;
        if count > bytes.len().saturating_sub(at) / 10 {
            return Err(bad("the volume count exceeds the bytes left"));
        }
        let mut settings = Self::new(bindings);
        for _ in 0..count {
            let bus = u64::from_le_bytes(take(&mut at, 8)?.try_into().unwrap());
            let level = u16::from_le_bytes(take(&mut at, 2)?.try_into().unwrap());
            settings.set_volume(bus, level)?;
        }
        if *version == 2 {
            if present == 0 {
                return Err(bad("unbound targets follow absent bindings"));
            }
            let count = u32::from_le_bytes(take(&mut at, 4)?.try_into().unwrap()) as usize;
            if count == 0 || count > bytes.len().saturating_sub(at) / 5 {
                return Err(bad("the unbound count is zero or exceeds the bytes left"));
            }
            for _ in 0..count {
                let player = Player(take(&mut at, 1)?[0]);
                let n = u32::from_le_bytes(take(&mut at, 4)?.try_into().unwrap()) as usize;
                let name = std::str::from_utf8(take(&mut at, n)?).ok();
                let name = name
                    .filter(|name| named(name))
                    .ok_or_else(|| bad("an unbound target is not a name the bindings accept"))?;
                let target = (player, name.to_owned());
                if settings.unbound.last().is_some_and(|last| *last >= target) {
                    return Err(bad("unbound targets are not in ascending order"));
                }
                settings.unbound.push(target);
            }
            let bound = settings.bindings.as_ref().map(targets).unwrap_or_default();
            if bound
                .iter()
                .any(|target| settings.unbound.binary_search(target).is_ok())
            {
                return Err(bad("an unbound target is also bound"));
            }
        }
        if at != bytes.len() {
            return Err(bad("bytes follow the last entry"));
        }
        Ok(settings)
    }
}

impl<V: crate::ViewStorage> Session<V> {
    /// What the player has removed once `next` replaces the current bindings:
    /// every target bound or removed before that `next` does not bind.
    pub(crate) fn unbound_after(&self, next: &Bindings) -> Vec<Target> {
        let mut unbound = self.unbound.clone();
        unbound.extend(self.device_bindings().map(targets).unwrap_or_default());
        unbound.sort();
        unbound.dedup();
        for target in targets(next) {
            if let Ok(at) = unbound.binary_search(&target) {
                unbound.remove(at);
            }
        }
        unbound
    }

    /// Restores player settings before input or a tick is admitted. The removed
    /// targets are the settings' own, whatever bindings the session had before.
    pub fn restore_settings(&mut self, settings: PlayerSettings) -> Result<(), Refusal> {
        let PlayerSettings {
            bindings,
            volumes,
            unbound,
        } = settings;
        if let Some(bindings) = bindings {
            match self.settings_bindings().is_some() {
                true => self.rebind(bindings)?,
                false => self.devices(bindings)?,
            }
        }
        self.volumes = volumes;
        self.unbound = unbound;
        Ok(())
    }

    /// Install the validated volumes alone, leaving active input rules untouched.
    pub fn restore_volumes(&mut self, settings: PlayerSettings) {
        self.volumes = settings.volumes;
    }

    /// Levels for a newly attached consumer, including settings restored at launch.
    pub fn volumes(&self) -> &[Volume] {
        &self.volumes
    }

    /// The current player settings, separate from the simulation.
    pub fn settings(&self) -> PlayerSettings {
        PlayerSettings {
            bindings: self.settings_bindings(),
            volumes: self.volumes.clone(),
            unbound: self.unbound.clone(),
        }
    }
}
