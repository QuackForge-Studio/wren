use crate::events::SimEvent;
use crate::snapshot::{EntityRecord, WorldSnapshot};
use glam::Vec2;
use std::collections::BTreeMap;
use thiserror::Error;
use wren_core::{
    AgentBrain, AudioEvent, Collider2D, Collider3D, DeterministicRng, EntityMeta, Health,
    Lifetime, Mesh3D, Score, Sprite, SpriteAnimation, StableId, StableIdGenerator, Stats, Tag,
    Text2D, Tilemap2D, Transform2D, Transform3D, Velocity, Velocity3D,
};

#[derive(Debug, Error)]
pub enum SimError {
    #[error("entity {0} does not exist")]
    EntityNotFound(StableId),
    #[error("entity id {0} already exists")]
    DuplicateId(StableId),
    #[error("snapshot version {0} is not supported")]
    UnsupportedSnapshotVersion(u32),
}

/// Deterministic ECS world wrapping `hecs::World` with a bidirectional `StableId <-> hecs::Entity` map.
pub struct WrenWorld {
    ecs: hecs::World,
    id_to_entity: BTreeMap<StableId, hecs::Entity>,
    entity_to_id: BTreeMap<u64, StableId>,
    name_to_id: BTreeMap<String, StableId>,
    id_gen: StableIdGenerator,
    pub tick: u64,
    pub dt: f32,
    pub rng: DeterministicRng,
    pub arena_bounds: Option<[f32; 4]>,
    pub globals: BTreeMap<String, f64>,
    pub recent_events: Vec<SimEvent>,
    pub recent_audio_events: Vec<AudioEvent>,
}

impl WrenWorld {
    pub fn new(seed: u64, dt: f32) -> Self {
        Self {
            ecs: hecs::World::new(),
            id_to_entity: BTreeMap::new(),
            entity_to_id: BTreeMap::new(),
            name_to_id: BTreeMap::new(),
            id_gen: StableIdGenerator::default(),
            tick: 0,
            dt: if dt > 0.0 && dt.is_finite() {
                dt
            } else {
                1.0 / 60.0
            },
            rng: DeterministicRng::new(seed),
            arena_bounds: None,
            globals: BTreeMap::new(),
            recent_events: Vec::new(),
            recent_audio_events: Vec::new(),
        }
    }

    pub fn entity_count(&self) -> usize {
        self.id_to_entity.len()
    }

    pub fn contains(&self, id: StableId) -> bool {
        self.id_to_entity.contains_key(&id)
    }

    pub fn all_ids(&self) -> Vec<StableId> {
        self.id_to_entity.keys().copied().collect()
    }

    pub fn find_by_name(&self, name: &str) -> Option<StableId> {
        self.name_to_id.get(name).copied()
    }

    pub fn hecs_entity(&self, id: StableId) -> Option<hecs::Entity> {
        self.id_to_entity.get(&id).copied()
    }

    pub fn stable_id(&self, entity: hecs::Entity) -> Option<StableId> {
        self.entity_to_id.get(&entity.to_bits().get()).copied()
    }

    pub fn ecs(&self) -> &hecs::World {
        &self.ecs
    }

    pub fn ecs_mut(&mut self) -> &mut hecs::World {
        &mut self.ecs
    }

    pub fn spawn_record(&mut self, mut record: EntityRecord) -> StableId {
        let id = if record.id == StableId::INVALID {
            self.id_gen.allocate()
        } else {
            self.id_gen.observe(record.id);
            record.id
        };
        record.id = id;
        let _ = self.insert_record_internal(record);
        id
    }

    pub fn spawn_with_id(&mut self, record: EntityRecord) -> Result<StableId, SimError> {
        if record.id == StableId::INVALID {
            return Ok(self.spawn_record(record));
        }
        if self.id_to_entity.contains_key(&record.id) {
            return Err(SimError::DuplicateId(record.id));
        }
        self.id_gen.observe(record.id);
        let id = record.id;
        self.insert_record_internal(record);
        Ok(id)
    }

    fn insert_record_internal(&mut self, record: EntityRecord) -> StableId {
        let id = record.id;
        if let Some(old_ent) = self.id_to_entity.remove(&id) {
            self.entity_to_id.remove(&old_ent.to_bits().get());
            let _ = self.ecs.despawn(old_ent);
        }

        let mut builder = hecs::EntityBuilder::new();
        builder.add(id);
        if let Some(meta) = record.meta {
            if let Some(ref name) = meta.name {
                self.name_to_id.insert(name.clone(), id);
            }
            builder.add(meta);
        }
        if let Some(c) = record.transform {
            builder.add(c);
        }
        if let Some(c) = record.velocity {
            builder.add(c);
        }
        if let Some(c) = record.collider {
            builder.add(c);
        }
        if let Some(c) = record.sprite {
            builder.add(c);
        }
        if let Some(c) = record.tag {
            builder.add(c);
        }
        if let Some(c) = record.health {
            builder.add(c);
        }
        if let Some(c) = record.lifetime {
            builder.add(c);
        }
        if let Some(c) = record.score {
            builder.add(c);
        }
        if let Some(c) = record.stats {
            builder.add(c);
        }
        if let Some(c) = record.agent_brain {
            builder.add(c);
        }
        if let Some(c) = record.sprite_anim {
            builder.add(c);
        }
        if let Some(c) = record.tilemap {
            builder.add(c);
        }
        if let Some(c) = record.transform3d {
            builder.add(c);
        }
        if let Some(c) = record.mesh3d {
            builder.add(c);
        }
        if let Some(c) = record.collider3d {
            builder.add(c);
        }
        if let Some(c) = record.velocity3d {
            builder.add(c);
        }
        if let Some(c) = record.text2d {
            builder.add(c);
        }

        let entity = self.ecs.spawn(builder.build());
        self.id_to_entity.insert(id, entity);
        self.entity_to_id.insert(entity.to_bits().get(), id);
        id
    }

    pub fn despawn(&mut self, id: StableId) -> bool {
        let Some(entity) = self.id_to_entity.remove(&id) else {
            return false;
        };
        self.entity_to_id.remove(&entity.to_bits().get());
        if let Ok(meta) = self.ecs.get::<&EntityMeta>(entity)
            && let Some(ref name) = meta.name
        {
            self.name_to_id.remove(name);
        }
        let _ = self.ecs.despawn(entity);
        true
    }

    pub fn get_record(&self, id: StableId) -> Option<EntityRecord> {
        let entity = self.id_to_entity.get(&id).copied()?;
        let er = self.ecs.entity(entity).ok()?;
        Some(EntityRecord {
            id,
            meta: er.get::<&EntityMeta>().map(|c| (*c).clone()),
            transform: er.get::<&Transform2D>().map(|c| (*c).clone()),
            velocity: er.get::<&Velocity>().map(|c| (*c).clone()),
            collider: er.get::<&Collider2D>().map(|c| (*c).clone()),
            sprite: er.get::<&Sprite>().map(|c| (*c).clone()),
            tag: er.get::<&Tag>().map(|c| (*c).clone()),
            health: er.get::<&Health>().map(|c| (*c).clone()),
            lifetime: er.get::<&Lifetime>().map(|c| (*c).clone()),
            score: er.get::<&Score>().map(|c| (*c).clone()),
            stats: er.get::<&Stats>().map(|c| (*c).clone()),
            agent_brain: er.get::<&AgentBrain>().map(|c| (*c).clone()),
            sprite_anim: er.get::<&SpriteAnimation>().map(|c| (*c).clone()),
            tilemap: er.get::<&Tilemap2D>().map(|c| (*c).clone()),
            transform3d: er.get::<&Transform3D>().map(|c| (*c).clone()),
            mesh3d: er.get::<&Mesh3D>().map(|c| (*c).clone()),
            collider3d: er.get::<&Collider3D>().map(|c| (*c).clone()),
            velocity3d: er.get::<&Velocity3D>().map(|c| (*c).clone()),
            text2d: er.get::<&Text2D>().map(|c| (*c).clone()),
        })
    }

    pub fn update_record(&mut self, record: EntityRecord) -> Result<(), SimError> {
        if !self.id_to_entity.contains_key(&record.id) {
            return Err(SimError::EntityNotFound(record.id));
        }
        // Remove any stale name mapping for this entity before re-inserting.
        let stale_names: Vec<String> = self
            .name_to_id
            .iter()
            .filter(|&(_, eid)| *eid == record.id)
            .map(|(name, _)| name.clone())
            .collect();
        for name in stale_names {
            self.name_to_id.remove(&name);
        }
        self.insert_record_internal(record);
        Ok(())
    }

    pub fn get_component<T: hecs::Component>(&self, id: StableId) -> Option<hecs::Ref<'_, T>> {
        let entity = self.id_to_entity.get(&id).copied()?;
        self.ecs.get::<&T>(entity).ok()
    }

    pub fn get_component_mut<T: hecs::Component>(
        &mut self,
        id: StableId,
    ) -> Option<hecs::RefMut<'_, T>> {
        let entity = self.id_to_entity.get(&id).copied()?;
        self.ecs.get::<&mut T>(entity).ok()
    }

    pub fn insert_component<T: hecs::Component>(
        &mut self,
        id: StableId,
        component: T,
    ) -> Result<(), SimError> {
        let entity = self
            .id_to_entity
            .get(&id)
            .copied()
            .ok_or(SimError::EntityNotFound(id))?;
        self.ecs
            .insert_one(entity, component)
            .map_err(|_| SimError::EntityNotFound(id))
    }

    pub fn remove_component<T: hecs::Component>(&mut self, id: StableId) -> Result<(), SimError> {
        let entity = self
            .id_to_entity
            .get(&id)
            .copied()
            .ok_or(SimError::EntityNotFound(id))?;
        let _ = self.ecs.remove_one::<T>(entity);
        Ok(())
    }

    pub fn entities_with_tag(&self, tag: &str) -> Vec<StableId> {
        let mut out = Vec::new();
        for (&id, &entity) in &self.id_to_entity {
            if let Ok(t) = self.ecs.get::<&Tag>(entity)
                && t.has(tag)
            {
                out.push(id);
            }
        }
        out
    }

    pub fn push_event(&mut self, event: SimEvent) {
        self.recent_events.push(event);
    }

    pub fn push_audio_event(&mut self, event: AudioEvent) {
        self.recent_audio_events.push(event);
    }

    /// Exports a full deterministic snapshot ordered by ascending `StableId`.
    pub fn snapshot(&self) -> WorldSnapshot {
        let entities = self
            .id_to_entity
            .keys()
            .filter_map(|id| self.get_record(*id))
            .collect();

        WorldSnapshot {
            version: WorldSnapshot::CURRENT_VERSION,
            tick: self.tick,
            dt: self.dt,
            rng: self.rng.state(),
            next_id: self.id_gen.next_raw(),
            arena_bounds: self.arena_bounds,
            globals: self.globals.clone(),
            entities,
            recent_events: self.recent_events.clone(),
            recent_audio_events: self.recent_audio_events.clone(),
        }
    }

    /// Restores the entire world state from a `WorldSnapshot`, rebuilding the 2-way `StableId <-> hecs::Entity` map.
    pub fn restore(&mut self, snap: &WorldSnapshot) -> Result<(), SimError> {
        if snap.version != WorldSnapshot::CURRENT_VERSION {
            return Err(SimError::UnsupportedSnapshotVersion(snap.version));
        }
        self.ecs.clear();
        self.id_to_entity.clear();
        self.entity_to_id.clear();
        self.name_to_id.clear();

        self.tick = snap.tick;
        self.dt = snap.dt;
        self.rng = DeterministicRng::from_state(&snap.rng);
        self.id_gen = StableIdGenerator::from_next(snap.next_id);
        self.arena_bounds = snap.arena_bounds;
        self.globals = snap.globals.clone();
        self.recent_events = snap.recent_events.clone();
        self.recent_audio_events = snap.recent_audio_events.clone();

        for rec in &snap.entities {
            self.id_gen.observe(rec.id);
            self.insert_record_internal(rec.clone());
        }
        Ok(())
    }

    pub fn state_hash(&self) -> String {
        self.snapshot().state_hash()
    }

    /// Advances simulation by 1 fixed-timestep tick with default physics only.
    pub fn step(&mut self, input: Option<&crate::input::InputFrame>) {
        self.step_with_rule(input, |_, _| {});
    }

    /// Advances simulation by 1 fixed-timestep tick, running custom gameplay rules before physics integration.
    pub fn step_with_rule(
        &mut self,
        input: Option<&crate::input::InputFrame>,
        mut rule: impl FnMut(&mut WrenWorld, Option<&crate::input::InputFrame>),
    ) {
        self.recent_events.clear();
        self.recent_audio_events.clear();
        self.tick = self.tick.saturating_add(1);
        rule(self, input);
        crate::physics::step_physics(self);
    }

    pub fn set_position(&mut self, id: StableId, pos: Vec2) -> Result<(), SimError> {
        let mut tr = self
            .get_component_mut::<Transform2D>(id)
            .ok_or(SimError::EntityNotFound(id))?;
        tr.position = pos;
        Ok(())
    }
}
