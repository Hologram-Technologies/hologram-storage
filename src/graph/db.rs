use std::collections::{HashMap, HashSet, VecDeque};

use super::entity::{
    Entity, EntityId, EntitySnapshot, EntityType, PropertyValue, compute_entity_id,
};
use super::relationship::{
    Relationship, RelationshipId, RelationshipSnapshot, RelationshipType, compute_relationship_id,
};
use super::temporal::{Clock, CommitData, CommitEvent, CommitOperation, SystemClock, Timestamp};
use super::traversal::{Direction, PathStep, TraversalQuery, TraversalResult};
use crate::error::StorageError;
use crate::storage::content::{ContentAddressingSystem, ContentHash};
use crate::storage::context::{Context, ContextDatabase};
use crate::storage::kv::KvStorage;

/// Temporal knowledge graph database.
///
/// Composes existing hologram-storage primitives:
/// - `ContentAddressingSystem` for immutable snapshot storage
/// - `ContextDatabase` for mutable HEAD pointer indexes
/// - `KvStorage` for secondary graph indexes
///
/// Every mutation creates a new content-addressed snapshot and a commit.
/// Old data is never overwritten (append-only).
pub struct TemporalGraphDb {
    cas: ContentAddressingSystem,
    entities: ContextDatabase<EntityId, Entity>,
    relationships: ContextDatabase<RelationshipId, Relationship>,
    type_index: KvStorage<EntityType, Vec<EntityId>>,
    outgoing_index: KvStorage<EntityId, Vec<RelationshipId>>,
    incoming_index: KvStorage<EntityId, Vec<RelationshipId>>,
    commit_log: Vec<ContentHash>,
    head_commit: Option<ContentHash>,
    clock: Box<dyn Clock>,
    next_relationship_nonce: u64,
    commit_subscribers: Vec<std::sync::mpsc::Sender<CommitEvent>>,
}

impl Default for TemporalGraphDb {
    fn default() -> Self {
        Self::new()
    }
}

impl TemporalGraphDb {
    pub fn new() -> Self {
        Self::with_clock(Box::new(SystemClock))
    }

    pub fn with_clock(clock: Box<dyn Clock>) -> Self {
        Self {
            cas: ContentAddressingSystem::new(),
            entities: ContextDatabase::new(),
            relationships: ContextDatabase::new(),
            type_index: KvStorage::new(),
            outgoing_index: KvStorage::new(),
            incoming_index: KvStorage::new(),
            commit_log: Vec::new(),
            head_commit: None,
            clock,
            next_relationship_nonce: 0,
            commit_subscribers: Vec::new(),
        }
    }

    // ---------------------------------------------------------------
    // Entity CRUD
    // ---------------------------------------------------------------

    /// Create an entity. Idempotent: same type + properties returns the same ID
    /// without creating a new commit.
    pub fn create_entity(
        &mut self,
        entity_type: EntityType,
        properties: HashMap<String, PropertyValue>,
        author: &str,
        message: &str,
    ) -> Result<EntityId, StorageError> {
        let entity_id = compute_entity_id(&entity_type, &properties);

        // Idempotent: if entity already exists, return existing ID
        if self.entities.exists(&entity_id)? {
            return Ok(entity_id);
        }

        let now = self.clock.now();

        // Create version 0 snapshot
        let snapshot = EntitySnapshot {
            entity_type: entity_type.clone(),
            properties,
            version: 0,
            parent_hash: None,
            created_at: now.as_nanos(),
        };

        let snapshot_bytes =
            serde_json::to_vec(&snapshot).map_err(|e| StorageError::SerializationFailed {
                detail: e.to_string(),
            })?;
        let snapshot_hash = self.cas.store(snapshot_bytes)?;

        // Create live entity record
        let entity = Entity {
            id: entity_id.clone(),
            entity_type: entity_type.clone(),
            head_hash: snapshot_hash.clone(),
            version: 0,
            created_at: now,
            updated_at: now,
        };

        // Store in ContextDatabase with metadata
        let mut ctx = Context::new();
        ctx.set("entity_type", entity_type.as_str());
        ctx.set("version", "0");
        self.entities.put(entity_id.clone(), entity, ctx)?;

        // Update type index
        let mut type_entries = self
            .type_index
            .get(&entity_type)?
            .cloned()
            .unwrap_or_default();
        type_entries.push(entity_id.clone());
        self.type_index.put(entity_type, type_entries)?;

        // Initialize adjacency indexes
        self.outgoing_index.put(entity_id.clone(), Vec::new())?;
        self.incoming_index.put(entity_id.clone(), Vec::new())?;

        // Create commit
        let op = CommitOperation::CreateEntity {
            entity_id_hash: entity_id.as_hash().as_bytes().to_vec(),
            snapshot_hash: snapshot_hash.as_bytes().to_vec(),
        };
        self.create_commit(vec![op], author, message)?;

        Ok(entity_id)
    }

    /// Get a reference to a live entity by ID.
    pub fn get_entity(&self, id: &EntityId) -> Result<Option<&Entity>, StorageError> {
        match self.entities.get(id)? {
            Some((entity, _ctx)) => Ok(Some(entity)),
            None => Ok(None),
        }
    }

    /// Get the current HEAD snapshot for an entity.
    pub fn get_entity_snapshot(
        &self,
        id: &EntityId,
    ) -> Result<Option<EntitySnapshot>, StorageError> {
        let entity = match self.get_entity(id)? {
            Some(e) => e,
            None => return Ok(None),
        };
        self.deserialize_entity_snapshot(&entity.head_hash)
            .map(Some)
    }

    /// Update an entity's properties, creating a new version.
    pub fn update_entity(
        &mut self,
        id: &EntityId,
        properties: HashMap<String, PropertyValue>,
        author: &str,
        message: &str,
    ) -> Result<ContentHash, StorageError> {
        let (old_entity, _) =
            self.entities
                .get(id)?
                .ok_or_else(|| StorageError::EntityNotFound {
                    id: format!("{id:?}"),
                })?;

        let old_head_hash = old_entity.head_hash.clone();
        let entity_type = old_entity.entity_type.clone();
        let old_version = old_entity.version;
        let created_at = old_entity.created_at;
        let now = self.clock.now();

        // Create new snapshot with incremented version
        let snapshot = EntitySnapshot {
            entity_type: entity_type.clone(),
            properties,
            version: old_version + 1,
            parent_hash: Some(old_head_hash.as_bytes().to_vec()),
            created_at: now.as_nanos(),
        };

        let snapshot_bytes =
            serde_json::to_vec(&snapshot).map_err(|e| StorageError::SerializationFailed {
                detail: e.to_string(),
            })?;
        let new_hash = self.cas.store(snapshot_bytes)?;

        // Update live entity
        let updated_entity = Entity {
            id: id.clone(),
            entity_type: entity_type.clone(),
            head_hash: new_hash.clone(),
            version: old_version + 1,
            created_at,
            updated_at: now,
        };

        let mut ctx = Context::new();
        ctx.set("entity_type", entity_type.as_str());
        ctx.set("version", (old_version + 1).to_string());
        self.entities.put(id.clone(), updated_entity, ctx)?;

        // Create commit
        let op = CommitOperation::UpdateEntity {
            entity_id_hash: id.as_hash().as_bytes().to_vec(),
            old_hash: old_head_hash.as_bytes().to_vec(),
            new_hash: new_hash.as_bytes().to_vec(),
        };
        self.create_commit(vec![op], author, message)?;

        Ok(new_hash)
    }

    /// Delete an entity and cascade-delete all its relationships.
    pub fn delete_entity(
        &mut self,
        id: &EntityId,
        author: &str,
        message: &str,
    ) -> Result<(), StorageError> {
        let (entity, _) = self
            .entities
            .get(id)?
            .ok_or_else(|| StorageError::EntityNotFound {
                id: format!("{id:?}"),
            })?;

        let last_hash = entity.head_hash.clone();
        let entity_type = entity.entity_type.clone();
        let mut ops = Vec::new();

        // Cascade-delete relationships
        let outgoing = self.outgoing_index.get(id)?.cloned().unwrap_or_default();
        let incoming = self.incoming_index.get(id)?.cloned().unwrap_or_default();

        let mut all_rel_ids: Vec<RelationshipId> = Vec::new();
        all_rel_ids.extend(outgoing);
        all_rel_ids.extend(incoming);
        // Deduplicate (a self-loop would appear in both)
        let unique_rel_ids: HashSet<RelationshipId> = all_rel_ids.into_iter().collect();

        for rel_id in unique_rel_ids {
            if let Some((rel, _)) = self.relationships.get(&rel_id)? {
                let rel_last_hash = rel.head_hash.clone();
                let rel_source = rel.source.clone();
                let rel_target = rel.target.clone();

                ops.push(CommitOperation::DeleteRelationship {
                    relationship_id_hash: rel_id.as_hash().as_bytes().to_vec(),
                    last_hash: rel_last_hash.as_bytes().to_vec(),
                });

                // Remove from other entity's adjacency index
                let other_id = if rel_source == *id {
                    &rel_target
                } else {
                    &rel_source
                };

                self.remove_from_adjacency_index(other_id, &rel_id)?;
                self.relationships.remove(&rel_id)?;
            }
        }

        // Remove entity
        ops.push(CommitOperation::DeleteEntity {
            entity_id_hash: id.as_hash().as_bytes().to_vec(),
            last_hash: last_hash.as_bytes().to_vec(),
        });

        self.entities.remove(id)?;
        self.outgoing_index.delete(id)?;
        self.incoming_index.delete(id)?;

        // Remove from type index
        if let Some(type_entries) = self.type_index.get(&entity_type)? {
            let filtered: Vec<EntityId> =
                type_entries.iter().filter(|e| *e != id).cloned().collect();
            self.type_index.put(entity_type, filtered)?;
        }

        self.create_commit(ops, author, message)?;
        Ok(())
    }

    // ---------------------------------------------------------------
    // Relationship CRUD
    // ---------------------------------------------------------------

    /// Create a relationship between two existing entities.
    #[allow(clippy::too_many_arguments)]
    pub fn create_relationship(
        &mut self,
        relationship_type: RelationshipType,
        source: EntityId,
        target: EntityId,
        properties: HashMap<String, PropertyValue>,
        context_string: &str,
        author: &str,
        message: &str,
    ) -> Result<RelationshipId, StorageError> {
        // Referential integrity: both entities must exist
        if !self.entities.exists(&source)? {
            return Err(StorageError::EntityNotFound {
                id: format!("{source:?}"),
            });
        }
        if !self.entities.exists(&target)? {
            return Err(StorageError::EntityNotFound {
                id: format!("{target:?}"),
            });
        }

        let nonce = self.next_relationship_nonce;
        self.next_relationship_nonce += 1;

        let rel_id = compute_relationship_id(
            &relationship_type,
            &source,
            &target,
            &properties,
            context_string,
            nonce,
        );

        let now = self.clock.now();

        let snapshot = RelationshipSnapshot {
            relationship_type: relationship_type.clone(),
            source_hash: source.as_hash().as_bytes().to_vec(),
            target_hash: target.as_hash().as_bytes().to_vec(),
            properties,
            context_string: context_string.to_string(),
            version: 0,
            parent_hash: None,
            created_at: now.as_nanos(),
        };

        let snapshot_bytes =
            serde_json::to_vec(&snapshot).map_err(|e| StorageError::SerializationFailed {
                detail: e.to_string(),
            })?;
        let snapshot_hash = self.cas.store(snapshot_bytes)?;

        let relationship = Relationship {
            id: rel_id.clone(),
            relationship_type: relationship_type.clone(),
            source: source.clone(),
            target: target.clone(),
            head_hash: snapshot_hash.clone(),
            version: 0,
            created_at: now,
            updated_at: now,
        };

        let mut ctx = Context::new();
        ctx.set("relationship_type", relationship_type.as_str());
        ctx.set("version", "0");
        self.relationships.put(rel_id.clone(), relationship, ctx)?;

        // Update adjacency indexes
        self.add_to_adjacency_index_outgoing(&source, &rel_id)?;
        self.add_to_adjacency_index_incoming(&target, &rel_id)?;

        // Create commit
        let op = CommitOperation::CreateRelationship {
            relationship_id_hash: rel_id.as_hash().as_bytes().to_vec(),
            snapshot_hash: snapshot_hash.as_bytes().to_vec(),
        };
        self.create_commit(vec![op], author, message)?;

        Ok(rel_id)
    }

    /// Get a reference to a live relationship by ID.
    pub fn get_relationship(
        &self,
        id: &RelationshipId,
    ) -> Result<Option<&Relationship>, StorageError> {
        match self.relationships.get(id)? {
            Some((rel, _ctx)) => Ok(Some(rel)),
            None => Ok(None),
        }
    }

    /// Update a relationship's properties, creating a new version.
    pub fn update_relationship(
        &mut self,
        id: &RelationshipId,
        properties: HashMap<String, PropertyValue>,
        author: &str,
        message: &str,
    ) -> Result<ContentHash, StorageError> {
        let (old_rel, _) =
            self.relationships
                .get(id)?
                .ok_or_else(|| StorageError::RelationshipNotFound {
                    id: format!("{id:?}"),
                })?;

        let old_head_hash = old_rel.head_hash.clone();
        let rel_type = old_rel.relationship_type.clone();
        let source = old_rel.source.clone();
        let target = old_rel.target.clone();
        let old_version = old_rel.version;
        let created_at = old_rel.created_at;
        let now = self.clock.now();

        // Retrieve old snapshot to get context_string
        let old_snapshot_bytes =
            self.cas
                .retrieve(&old_head_hash)?
                .ok_or_else(|| StorageError::InternalError {
                    detail: "relationship snapshot missing from CAS".into(),
                })?;
        let old_snapshot: RelationshipSnapshot = serde_json::from_slice(&old_snapshot_bytes)
            .map_err(|e| StorageError::DeserializationFailed {
                detail: e.to_string(),
            })?;

        let snapshot = RelationshipSnapshot {
            relationship_type: rel_type.clone(),
            source_hash: source.as_hash().as_bytes().to_vec(),
            target_hash: target.as_hash().as_bytes().to_vec(),
            properties,
            context_string: old_snapshot.context_string,
            version: old_version + 1,
            parent_hash: Some(old_head_hash.as_bytes().to_vec()),
            created_at: now.as_nanos(),
        };

        let snapshot_bytes =
            serde_json::to_vec(&snapshot).map_err(|e| StorageError::SerializationFailed {
                detail: e.to_string(),
            })?;
        let new_hash = self.cas.store(snapshot_bytes)?;

        let updated_rel = Relationship {
            id: id.clone(),
            relationship_type: rel_type.clone(),
            source,
            target,
            head_hash: new_hash.clone(),
            version: old_version + 1,
            created_at,
            updated_at: now,
        };

        let mut ctx = Context::new();
        ctx.set("relationship_type", rel_type.as_str());
        ctx.set("version", (old_version + 1).to_string());
        self.relationships.put(id.clone(), updated_rel, ctx)?;

        let op = CommitOperation::UpdateRelationship {
            relationship_id_hash: id.as_hash().as_bytes().to_vec(),
            old_hash: old_head_hash.as_bytes().to_vec(),
            new_hash: new_hash.as_bytes().to_vec(),
        };
        self.create_commit(vec![op], author, message)?;

        Ok(new_hash)
    }

    /// Delete a single relationship.
    pub fn delete_relationship(
        &mut self,
        id: &RelationshipId,
        author: &str,
        message: &str,
    ) -> Result<(), StorageError> {
        let (rel, _) =
            self.relationships
                .get(id)?
                .ok_or_else(|| StorageError::RelationshipNotFound {
                    id: format!("{id:?}"),
                })?;

        let last_hash = rel.head_hash.clone();
        let source = rel.source.clone();
        let target = rel.target.clone();

        self.remove_from_adjacency_index(&source, id)?;
        self.remove_from_adjacency_index(&target, id)?;
        self.relationships.remove(id)?;

        let op = CommitOperation::DeleteRelationship {
            relationship_id_hash: id.as_hash().as_bytes().to_vec(),
            last_hash: last_hash.as_bytes().to_vec(),
        };
        self.create_commit(vec![op], author, message)?;

        Ok(())
    }

    // ---------------------------------------------------------------
    // Temporal queries
    // ---------------------------------------------------------------

    /// Get the full version history for an entity (oldest first).
    pub fn entity_history(&self, id: &EntityId) -> Result<Vec<EntitySnapshot>, StorageError> {
        let entity = self
            .get_entity(id)?
            .ok_or_else(|| StorageError::EntityNotFound {
                id: format!("{id:?}"),
            })?;

        let mut snapshots = Vec::new();
        let mut current_hash = Some(entity.head_hash.clone());

        while let Some(hash) = current_hash {
            let snapshot = self.deserialize_entity_snapshot(&hash)?;
            let parent = snapshot
                .parent_hash
                .as_ref()
                .map(|bytes| ContentHash::from_bytes(bytes));
            snapshots.push(snapshot);
            current_hash = parent;
        }

        snapshots.reverse(); // oldest first
        Ok(snapshots)
    }

    /// Get entity snapshot at a specific version number.
    pub fn entity_at_version(
        &self,
        id: &EntityId,
        version: u64,
    ) -> Result<Option<EntitySnapshot>, StorageError> {
        let history = self.entity_history(id)?;
        Ok(history.into_iter().find(|s| s.version == version))
    }

    /// Get the most recent entity snapshot whose created_at <= target timestamp.
    pub fn entity_at_timestamp(
        &self,
        id: &EntityId,
        timestamp: Timestamp,
    ) -> Result<Option<EntitySnapshot>, StorageError> {
        let history = self.entity_history(id)?;
        let target_nanos = timestamp.as_nanos();
        Ok(history
            .into_iter()
            .rev()
            .find(|s| s.created_at <= target_nanos))
    }

    // ---------------------------------------------------------------
    // Graph traversal
    // ---------------------------------------------------------------

    /// Get direct neighbors in the specified direction.
    pub fn neighbors(
        &self,
        id: &EntityId,
        direction: Direction,
    ) -> Result<Vec<(RelationshipId, EntityId)>, StorageError> {
        if !self.entities.exists(id)? {
            return Err(StorageError::EntityNotFound {
                id: format!("{id:?}"),
            });
        }

        let mut results = Vec::new();

        if matches!(direction, Direction::Outgoing | Direction::Both)
            && let Some(rel_ids) = self.outgoing_index.get(id)?
        {
            for rel_id in rel_ids {
                if let Some(rel) = self.get_relationship(rel_id)? {
                    results.push((rel_id.clone(), rel.target.clone()));
                }
            }
        }

        if matches!(direction, Direction::Incoming | Direction::Both)
            && let Some(rel_ids) = self.incoming_index.get(id)?
        {
            for rel_id in rel_ids {
                if let Some(rel) = self.get_relationship(rel_id)? {
                    results.push((rel_id.clone(), rel.source.clone()));
                }
            }
        }

        Ok(results)
    }

    /// BFS traversal from a start entity with depth bounds and cycle detection.
    pub fn traverse(&self, query: TraversalQuery) -> Result<TraversalResult, StorageError> {
        if !self.entities.exists(&query.start)? {
            return Err(StorageError::EntityNotFound {
                id: format!("{:?}", query.start),
            });
        }

        let mut visited: HashSet<EntityId> = HashSet::new();
        let mut visited_order: Vec<EntityId> = Vec::new();
        let mut paths: Vec<Vec<PathStep>> = Vec::new();
        let mut queue: VecDeque<(EntityId, usize, Vec<PathStep>)> = VecDeque::new();

        visited.insert(query.start.clone());
        visited_order.push(query.start.clone());

        let start_step = PathStep {
            entity_id: query.start.clone(),
            relationship: None,
            relationship_type: None,
        };

        if query.max_depth == 0 {
            return Ok(TraversalResult {
                paths,
                visited_entities: visited_order,
            });
        }

        queue.push_back((query.start.clone(), 0, vec![start_step]));

        while let Some((current_id, depth, current_path)) = queue.pop_front() {
            if depth >= query.max_depth {
                if current_path.len() > 1 {
                    paths.push(current_path);
                }
                continue;
            }

            let neighbor_results = self.neighbors(&current_id, query.direction)?;

            let mut expanded = false;
            for (rel_id, neighbor_id) in neighbor_results {
                // Apply relationship type filter
                if let Some(ref filter) = query.relationship_filter
                    && let Some(rel) = self.get_relationship(&rel_id)?
                    && !filter.contains(&rel.relationship_type)
                {
                    continue;
                }

                // Apply entity type filter
                if let Some(ref filter) = query.entity_type_filter
                    && let Some(entity) = self.get_entity(&neighbor_id)?
                    && !filter.contains(&entity.entity_type)
                {
                    continue;
                }

                // Cycle detection
                if visited.contains(&neighbor_id) {
                    continue;
                }

                visited.insert(neighbor_id.clone());
                visited_order.push(neighbor_id.clone());

                let rel_type = self
                    .get_relationship(&rel_id)?
                    .map(|r| r.relationship_type.clone());

                let mut new_path = current_path.clone();
                new_path.push(PathStep {
                    entity_id: neighbor_id.clone(),
                    relationship: Some(rel_id),
                    relationship_type: rel_type,
                });

                expanded = true;
                queue.push_back((neighbor_id, depth + 1, new_path));
            }

            if !expanded && current_path.len() > 1 {
                paths.push(current_path);
            }
        }

        Ok(TraversalResult {
            paths,
            visited_entities: visited_order,
        })
    }

    /// Get all relationships for an entity with optional type filtering.
    pub fn relationships_of(
        &self,
        id: &EntityId,
        direction: Direction,
        type_filter: Option<&RelationshipType>,
    ) -> Result<Vec<RelationshipId>, StorageError> {
        let neighbor_results = self.neighbors(id, direction)?;
        let mut result = Vec::new();

        for (rel_id, _) in neighbor_results {
            if let Some(filter) = type_filter {
                if let Some(rel) = self.get_relationship(&rel_id)?
                    && rel.relationship_type == *filter
                {
                    result.push(rel_id);
                }
            } else {
                result.push(rel_id);
            }
        }

        Ok(result)
    }

    /// Get all entity IDs of a given type.
    pub fn entities_by_type(
        &self,
        entity_type: &EntityType,
    ) -> Result<Vec<EntityId>, StorageError> {
        Ok(self
            .type_index
            .get(entity_type)?
            .cloned()
            .unwrap_or_default())
    }

    // ---------------------------------------------------------------
    // Commit log
    // ---------------------------------------------------------------

    /// Get a commit by its hash.
    pub fn get_commit(&self, hash: &ContentHash) -> Result<Option<CommitData>, StorageError> {
        match self.cas.retrieve(hash)? {
            Some(bytes) => {
                let commit: CommitData = serde_json::from_slice(&bytes).map_err(|e| {
                    StorageError::DeserializationFailed {
                        detail: e.to_string(),
                    }
                })?;
                Ok(Some(commit))
            }
            None => Ok(None),
        }
    }

    /// Get the full commit log (ordered list of commit hashes).
    pub fn commit_log(&self) -> &[ContentHash] {
        &self.commit_log
    }

    /// Get the HEAD commit hash.
    pub fn head_commit(&self) -> Option<&ContentHash> {
        self.head_commit.as_ref()
    }

    /// Subscribe to the commit log. Returns a receiver yielding a `CommitEvent`
    /// for every commit created after this call, in commit order. External
    /// observers (e.g. a replication or relationship-index service) use this to
    /// follow mutations without polling. Receivers whose consumer has been
    /// dropped are pruned on the next commit.
    pub fn subscribe_commits(&mut self) -> std::sync::mpsc::Receiver<CommitEvent> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.commit_subscribers.push(tx);
        rx
    }

    // ---------------------------------------------------------------
    // Internal helpers
    // ---------------------------------------------------------------

    fn create_commit(
        &mut self,
        operations: Vec<CommitOperation>,
        author: &str,
        message: &str,
    ) -> Result<ContentHash, StorageError> {
        let now = self.clock.now();
        let commit = CommitData {
            parent_commit: self.head_commit.as_ref().map(|h| h.as_bytes().to_vec()),
            timestamp: now.as_nanos(),
            author: author.to_string(),
            message: message.to_string(),
            operations,
        };

        let bytes = serde_json::to_vec(&commit).map_err(|e| StorageError::SerializationFailed {
            detail: e.to_string(),
        })?;
        let hash = self.cas.store(bytes)?;

        self.commit_log.push(hash.clone());
        self.head_commit = Some(hash.clone());

        if !self.commit_subscribers.is_empty() {
            let event = CommitEvent {
                commit_hash: hash.clone(),
                commit: commit.clone(),
            };
            self.commit_subscribers
                .retain(|tx| tx.send(event.clone()).is_ok());
        }

        Ok(hash)
    }

    fn deserialize_entity_snapshot(
        &self,
        hash: &ContentHash,
    ) -> Result<EntitySnapshot, StorageError> {
        let bytes = self
            .cas
            .retrieve(hash)?
            .ok_or_else(|| StorageError::InternalError {
                detail: "entity snapshot missing from CAS".into(),
            })?;
        serde_json::from_slice(&bytes).map_err(|e| StorageError::DeserializationFailed {
            detail: e.to_string(),
        })
    }

    fn add_to_adjacency_index_outgoing(
        &mut self,
        entity_id: &EntityId,
        rel_id: &RelationshipId,
    ) -> Result<(), StorageError> {
        let mut entries = self
            .outgoing_index
            .get(entity_id)?
            .cloned()
            .unwrap_or_default();
        entries.push(rel_id.clone());
        self.outgoing_index.put(entity_id.clone(), entries)?;
        Ok(())
    }

    fn add_to_adjacency_index_incoming(
        &mut self,
        entity_id: &EntityId,
        rel_id: &RelationshipId,
    ) -> Result<(), StorageError> {
        let mut entries = self
            .incoming_index
            .get(entity_id)?
            .cloned()
            .unwrap_or_default();
        entries.push(rel_id.clone());
        self.incoming_index.put(entity_id.clone(), entries)?;
        Ok(())
    }

    fn remove_from_adjacency_index(
        &mut self,
        entity_id: &EntityId,
        rel_id: &RelationshipId,
    ) -> Result<(), StorageError> {
        // Remove from outgoing
        if let Some(entries) = self.outgoing_index.get(entity_id)? {
            let filtered: Vec<RelationshipId> =
                entries.iter().filter(|r| *r != rel_id).cloned().collect();
            self.outgoing_index.put(entity_id.clone(), filtered)?;
        }
        // Remove from incoming
        if let Some(entries) = self.incoming_index.get(entity_id)? {
            let filtered: Vec<RelationshipId> =
                entries.iter().filter(|r| *r != rel_id).cloned().collect();
            self.incoming_index.put(entity_id.clone(), filtered)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::temporal::TestClock;

    fn create_test_db() -> TemporalGraphDb {
        TemporalGraphDb::with_clock(Box::new(TestClock::new(1_000_000)))
    }

    // -- Entity CRUD --

    #[test]
    fn create_and_retrieve_entity() {
        let mut db = create_test_db();
        let props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Alice".into()))]
                .into_iter()
                .collect();

        let id = db
            .create_entity(EntityType::new("Person"), props, "test", "create Alice")
            .unwrap();

        let entity = db.get_entity(&id).unwrap().unwrap();
        assert_eq!(entity.version, 0);
        assert_eq!(entity.entity_type, EntityType::new("Person"));
    }

    #[test]
    fn idempotent_entity_creation() {
        let mut db = create_test_db();
        let props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Alpha".into()))]
                .into_iter()
                .collect();

        let id1 = db
            .create_entity(EntityType::new("Project"), props.clone(), "test", "c1")
            .unwrap();
        let commits_after_first = db.commit_log().len();

        let id2 = db
            .create_entity(EntityType::new("Project"), props, "test", "c2")
            .unwrap();

        assert_eq!(id1, id2);
        assert_eq!(db.commit_log().len(), commits_after_first);
    }

    #[test]
    fn update_entity_increments_version() {
        let mut db = create_test_db();
        let id = db
            .create_entity(
                EntityType::new("Person"),
                [("name".into(), PropertyValue::String("Bob".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "create",
            )
            .unwrap();

        db.update_entity(
            &id,
            [
                ("name".into(), PropertyValue::String("Bob".into())),
                ("role".into(), PropertyValue::String("Engineer".into())),
            ]
            .into_iter()
            .collect(),
            "test",
            "promote",
        )
        .unwrap();

        let entity = db.get_entity(&id).unwrap().unwrap();
        assert_eq!(entity.version, 1);
    }

    #[test]
    fn delete_entity_removes_it() {
        let mut db = create_test_db();
        let id = db
            .create_entity(EntityType::new("Temp"), HashMap::new(), "test", "create")
            .unwrap();

        db.delete_entity(&id, "test", "delete").unwrap();
        assert!(db.get_entity(&id).unwrap().is_none());
    }

    #[test]
    fn update_deleted_entity_fails() {
        let mut db = create_test_db();
        let id = db
            .create_entity(EntityType::new("Temp"), HashMap::new(), "test", "create")
            .unwrap();
        db.delete_entity(&id, "test", "delete").unwrap();

        let result = db.update_entity(
            &id,
            [("k".into(), PropertyValue::String("v".into()))]
                .into_iter()
                .collect(),
            "test",
            "update",
        );
        assert!(result.is_err());
    }

    // -- Relationship CRUD --

    #[test]
    fn create_and_retrieve_relationship() {
        let mut db = create_test_db();
        let a = db
            .create_entity(
                EntityType::new("Person"),
                [("name".into(), PropertyValue::String("A".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "a",
            )
            .unwrap();
        let b = db
            .create_entity(
                EntityType::new("Company"),
                [("name".into(), PropertyValue::String("B".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "b",
            )
            .unwrap();

        let rel_id = db
            .create_relationship(
                RelationshipType::new("WORKS_AT"),
                a,
                b,
                HashMap::new(),
                "A works at B",
                "test",
                "rel",
            )
            .unwrap();

        let rel = db.get_relationship(&rel_id).unwrap().unwrap();
        assert_eq!(rel.relationship_type, RelationshipType::new("WORKS_AT"));
        assert_eq!(rel.version, 0);
    }

    #[test]
    fn relationship_referential_integrity() {
        let mut db = create_test_db();
        let a = db
            .create_entity(EntityType::new("Node"), HashMap::new(), "test", "a")
            .unwrap();

        let fake_id = compute_entity_id(
            &EntityType::new("Fake"),
            &[("x".into(), PropertyValue::String("y".into()))]
                .into_iter()
                .collect(),
        );

        let result = db.create_relationship(
            RelationshipType::new("LINKS"),
            a,
            fake_id,
            HashMap::new(),
            "",
            "test",
            "rel",
        );
        assert!(result.is_err());
    }

    #[test]
    fn cascade_delete_removes_relationships() {
        let mut db = create_test_db();
        let a = db
            .create_entity(
                EntityType::new("Person"),
                [("name".into(), PropertyValue::String("A".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "a",
            )
            .unwrap();
        let b = db
            .create_entity(
                EntityType::new("Person"),
                [("name".into(), PropertyValue::String("B".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "b",
            )
            .unwrap();

        let rel_id = db
            .create_relationship(
                RelationshipType::new("KNOWS"),
                a.clone(),
                b.clone(),
                HashMap::new(),
                "A knows B",
                "test",
                "rel",
            )
            .unwrap();

        db.delete_entity(&a, "test", "delete A").unwrap();

        assert!(db.get_entity(&a).unwrap().is_none());
        assert!(db.get_relationship(&rel_id).unwrap().is_none());
        assert!(db.get_entity(&b).unwrap().is_some());
    }

    // -- Temporal queries --

    #[test]
    fn entity_history_returns_all_versions() {
        let mut db = create_test_db();
        let id = db
            .create_entity(
                EntityType::new("Doc"),
                [("title".into(), PropertyValue::String("v0".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "create",
            )
            .unwrap();

        db.update_entity(
            &id,
            [("title".into(), PropertyValue::String("v1".into()))]
                .into_iter()
                .collect(),
            "test",
            "u1",
        )
        .unwrap();
        db.update_entity(
            &id,
            [("title".into(), PropertyValue::String("v2".into()))]
                .into_iter()
                .collect(),
            "test",
            "u2",
        )
        .unwrap();

        let history = db.entity_history(&id).unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].version, 0);
        assert_eq!(history[1].version, 1);
        assert_eq!(history[2].version, 2);
    }

    #[test]
    fn entity_at_version_returns_correct_snapshot() {
        let mut db = create_test_db();
        let id = db
            .create_entity(
                EntityType::new("Doc"),
                [("title".into(), PropertyValue::String("original".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "create",
            )
            .unwrap();

        db.update_entity(
            &id,
            [("title".into(), PropertyValue::String("updated".into()))]
                .into_iter()
                .collect(),
            "test",
            "update",
        )
        .unwrap();

        let snap = db.entity_at_version(&id, 0).unwrap().unwrap();
        assert_eq!(
            snap.properties.get("title"),
            Some(&PropertyValue::String("original".into()))
        );

        let snap = db.entity_at_version(&id, 1).unwrap().unwrap();
        assert_eq!(
            snap.properties.get("title"),
            Some(&PropertyValue::String("updated".into()))
        );

        assert!(db.entity_at_version(&id, 99).unwrap().is_none());
    }

    #[test]
    fn entity_at_timestamp_returns_correct_snapshot() {
        let clock = TestClock::new(1000);
        let mut db = TemporalGraphDb::with_clock(Box::new(clock));

        let id = db
            .create_entity(
                EntityType::new("Event"),
                [("state".into(), PropertyValue::String("created".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "create",
            )
            .unwrap();

        // The TestClock auto-increments, so the update will have a later timestamp
        db.update_entity(
            &id,
            [("state".into(), PropertyValue::String("updated".into()))]
                .into_iter()
                .collect(),
            "test",
            "update",
        )
        .unwrap();

        // Query at timestamp 0 (before creation)
        let result = db.entity_at_timestamp(&id, Timestamp::new(0)).unwrap();
        assert!(result.is_none());
    }

    // -- Commit log --

    #[test]
    fn commit_log_tracks_mutations() {
        let mut db = create_test_db();
        assert!(db.commit_log().is_empty());
        assert!(db.head_commit().is_none());

        db.create_entity(EntityType::new("Node"), HashMap::new(), "test", "c1")
            .unwrap();
        assert_eq!(db.commit_log().len(), 1);
        assert!(db.head_commit().is_some());

        let commit = db.get_commit(&db.commit_log()[0].clone()).unwrap().unwrap();
        assert_eq!(commit.author, "test");
        assert_eq!(commit.message, "c1");
        assert!(commit.parent_commit.is_none());
    }

    #[test]
    fn commit_chain_has_parents() {
        let mut db = create_test_db();

        db.create_entity(
            EntityType::new("A"),
            [("id".into(), PropertyValue::String("a".into()))]
                .into_iter()
                .collect(),
            "test",
            "c1",
        )
        .unwrap();
        db.create_entity(
            EntityType::new("B"),
            [("id".into(), PropertyValue::String("b".into()))]
                .into_iter()
                .collect(),
            "test",
            "c2",
        )
        .unwrap();

        let c1 = db.get_commit(&db.commit_log()[0].clone()).unwrap().unwrap();
        let c2 = db.get_commit(&db.commit_log()[1].clone()).unwrap().unwrap();

        assert!(c1.parent_commit.is_none());
        assert!(c2.parent_commit.is_some());
    }

    // -- Traversal --

    #[test]
    fn neighbors_outgoing() {
        let mut db = create_test_db();
        let a = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("A".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "a",
            )
            .unwrap();
        let b = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("B".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "b",
            )
            .unwrap();

        db.create_relationship(
            RelationshipType::new("LINKS"),
            a.clone(),
            b.clone(),
            HashMap::new(),
            "",
            "test",
            "rel",
        )
        .unwrap();

        let n = db.neighbors(&a, Direction::Outgoing).unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].1, b);

        let n = db.neighbors(&a, Direction::Incoming).unwrap();
        assert!(n.is_empty());
    }

    #[test]
    fn traverse_respects_max_depth() {
        let mut db = create_test_db();
        let a = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("A".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "a",
            )
            .unwrap();
        let b = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("B".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "b",
            )
            .unwrap();
        let c = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("C".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "c",
            )
            .unwrap();
        let d = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("D".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "d",
            )
            .unwrap();

        db.create_relationship(
            RelationshipType::new("NEXT"),
            a.clone(),
            b.clone(),
            HashMap::new(),
            "",
            "test",
            "r1",
        )
        .unwrap();
        db.create_relationship(
            RelationshipType::new("NEXT"),
            b.clone(),
            c.clone(),
            HashMap::new(),
            "",
            "test",
            "r2",
        )
        .unwrap();
        db.create_relationship(
            RelationshipType::new("NEXT"),
            c.clone(),
            d.clone(),
            HashMap::new(),
            "",
            "test",
            "r3",
        )
        .unwrap();

        let result = db
            .traverse(TraversalQuery {
                start: a.clone(),
                direction: Direction::Outgoing,
                relationship_filter: None,
                max_depth: 2,
                entity_type_filter: None,
            })
            .unwrap();

        assert!(result.visited_entities.contains(&a));
        assert!(result.visited_entities.contains(&b));
        assert!(result.visited_entities.contains(&c));
        assert!(!result.visited_entities.contains(&d));
    }

    #[test]
    fn traverse_handles_cycles() {
        let mut db = create_test_db();
        let a = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("A".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "a",
            )
            .unwrap();
        let b = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("B".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "b",
            )
            .unwrap();
        let c = db
            .create_entity(
                EntityType::new("Node"),
                [("name".into(), PropertyValue::String("C".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "c",
            )
            .unwrap();

        db.create_relationship(
            RelationshipType::new("NEXT"),
            a.clone(),
            b.clone(),
            HashMap::new(),
            "",
            "test",
            "r1",
        )
        .unwrap();
        db.create_relationship(
            RelationshipType::new("NEXT"),
            b.clone(),
            c.clone(),
            HashMap::new(),
            "",
            "test",
            "r2",
        )
        .unwrap();
        db.create_relationship(
            RelationshipType::new("NEXT"),
            c.clone(),
            a.clone(),
            HashMap::new(),
            "",
            "test",
            "r3",
        )
        .unwrap();

        let result = db
            .traverse(TraversalQuery {
                start: a.clone(),
                direction: Direction::Outgoing,
                relationship_filter: None,
                max_depth: 100,
                entity_type_filter: None,
            })
            .unwrap();

        assert_eq!(result.visited_entities.len(), 3);
    }

    #[test]
    fn entities_by_type_returns_correct_set() {
        let mut db = create_test_db();
        db.create_entity(
            EntityType::new("Person"),
            [("name".into(), PropertyValue::String("Alice".into()))]
                .into_iter()
                .collect(),
            "test",
            "1",
        )
        .unwrap();
        db.create_entity(
            EntityType::new("Person"),
            [("name".into(), PropertyValue::String("Bob".into()))]
                .into_iter()
                .collect(),
            "test",
            "2",
        )
        .unwrap();
        db.create_entity(
            EntityType::new("Company"),
            [("name".into(), PropertyValue::String("Acme".into()))]
                .into_iter()
                .collect(),
            "test",
            "3",
        )
        .unwrap();

        let persons = db.entities_by_type(&EntityType::new("Person")).unwrap();
        assert_eq!(persons.len(), 2);

        let companies = db.entities_by_type(&EntityType::new("Company")).unwrap();
        assert_eq!(companies.len(), 1);

        let unknown = db.entities_by_type(&EntityType::new("Unknown")).unwrap();
        assert!(unknown.is_empty());
    }

    #[test]
    fn relationships_of_with_type_filter() {
        let mut db = create_test_db();
        let a = db
            .create_entity(
                EntityType::new("Person"),
                [("name".into(), PropertyValue::String("A".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "a",
            )
            .unwrap();
        let b = db
            .create_entity(
                EntityType::new("Person"),
                [("name".into(), PropertyValue::String("B".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "b",
            )
            .unwrap();

        db.create_relationship(
            RelationshipType::new("KNOWS"),
            a.clone(),
            b.clone(),
            HashMap::new(),
            "",
            "test",
            "r1",
        )
        .unwrap();
        db.create_relationship(
            RelationshipType::new("MANAGES"),
            a.clone(),
            b.clone(),
            HashMap::new(),
            "",
            "test",
            "r2",
        )
        .unwrap();

        let all = db.relationships_of(&a, Direction::Outgoing, None).unwrap();
        assert_eq!(all.len(), 2);

        let knows_type = RelationshipType::new("KNOWS");
        let knows = db
            .relationships_of(&a, Direction::Outgoing, Some(&knows_type))
            .unwrap();
        assert_eq!(knows.len(), 1);
    }
}

#[cfg(test)]
mod distribution_seam_tests {
    use super::*;

    #[test]
    fn live_records_serialize_losslessly_hs_16() {
        let mut graph = TemporalGraphDb::new();
        let a = graph
            .create_entity(EntityType::new("Person"), HashMap::new(), "bdd", "a")
            .unwrap();
        let b = graph
            .create_entity(EntityType::new("Person"), HashMap::new(), "bdd", "b")
            .unwrap();
        let rel_id = graph
            .create_relationship(
                RelationshipType::new("KNOWS"),
                a.clone(),
                b.clone(),
                HashMap::new(),
                "default",
                "bdd",
                "a knows b",
            )
            .unwrap();

        // Entity round-trips losslessly.
        let entity = graph.get_entity(&a).unwrap().expect("entity exists");
        let entity_bytes = serde_json::to_vec(entity).unwrap();
        let entity_back: Entity = serde_json::from_slice(&entity_bytes).unwrap();
        assert_eq!(entity_back.id, entity.id);
        assert_eq!(serde_json::to_vec(&entity_back).unwrap(), entity_bytes);

        // RelationshipId round-trips losslessly.
        let rid_bytes = serde_json::to_vec(&rel_id).unwrap();
        let rid_back: RelationshipId = serde_json::from_slice(&rid_bytes).unwrap();
        assert_eq!(rid_back.as_hash(), rel_id.as_hash());

        // Relationship round-trips losslessly.
        let rel = graph
            .get_relationship(&rel_id)
            .unwrap()
            .expect("relationship exists");
        let rel_bytes = serde_json::to_vec(rel).unwrap();
        let rel_back: Relationship = serde_json::from_slice(&rel_bytes).unwrap();
        assert_eq!(rel_back.source, rel.source);
        assert_eq!(rel_back.target, rel.target);
        assert_eq!(serde_json::to_vec(&rel_back).unwrap(), rel_bytes);
    }

    #[test]
    fn commit_log_publishes_events_to_subscribers_hs_17() {
        let mut graph = TemporalGraphDb::new();
        let rx = graph.subscribe_commits();

        // A create publishes exactly one event carrying a CreateEntity op.
        let id = graph
            .create_entity(EntityType::new("Doc"), HashMap::new(), "bdd", "create")
            .unwrap();
        let event = rx.try_recv().expect("create publishes a commit event");
        assert_eq!(event.commit_hash, *graph.head_commit().unwrap());
        assert!(matches!(
            event.commit.operations.as_slice(),
            [CommitOperation::CreateEntity { .. }]
        ));

        // An idempotent re-create performs no commit, so nothing is published.
        let _ = graph
            .create_entity(EntityType::new("Doc"), HashMap::new(), "bdd", "create")
            .unwrap();
        assert!(rx.try_recv().is_err(), "idempotent create must not publish");

        // A distinct mutation publishes the next event.
        graph
            .update_entity(
                &id,
                HashMap::from([("v".into(), PropertyValue::Integer(1))]),
                "bdd",
                "update",
            )
            .unwrap();
        let event = rx.try_recv().expect("update publishes a commit event");
        assert!(matches!(
            event.commit.operations.as_slice(),
            [CommitOperation::UpdateEntity { .. }]
        ));
    }
}
