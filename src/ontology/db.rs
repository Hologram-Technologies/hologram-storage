use std::collections::HashMap;

use crate::storage::content::{ContentAddressingSystem, ContentHash};
use crate::graph::entity::{EntityId, EntitySnapshot, EntityType, PropertyValue};
use crate::error::StorageError;
use crate::graph::db::TemporalGraphDb;
use crate::graph::relationship::{RelationshipId, RelationshipType};
use crate::graph::temporal::{Clock, CommitData, Timestamp};
use crate::graph::traversal::{Direction, TraversalQuery, TraversalResult};

use super::class::ClassId;
use super::{Ontology, OntologyId};

/// Ontology-aware graph database with per-class CAS partitions.
///
/// Each non-abstract class in the ontology gets its own `ContentAddressingSystem`.
/// Entity snapshots are stored in the CAS partition for their leaf class.
/// Querying an ancestor class resolves through the ontology to union over
/// descendant partitions.
///
/// Wraps `TemporalGraphDb` for all graph operations (entity records,
/// relationship CRUD, traversal, temporal queries). The inner graph
/// uses `EntityType` strings derived from `ClassId`.
pub struct OntologicalGraphDb {
    graph: TemporalGraphDb,
    ontology: Ontology,
    /// Per-class CAS partitions. One CAS per non-abstract class.
    class_stores: HashMap<ClassId, ContentAddressingSystem>,
    /// Meta-CAS for ontology snapshots.
    meta_cas: ContentAddressingSystem,
    /// Tracks which class each entity belongs to.
    entity_class_index: HashMap<EntityId, ClassId>,
}

impl OntologicalGraphDb {
    /// Create a new ontological graph database.
    ///
    /// Allocates a CAS partition for each non-abstract class in the ontology.
    pub fn new(ontology: Ontology) -> Self {
        let class_stores: HashMap<ClassId, ContentAddressingSystem> = ontology
            .concrete_classes()
            .into_iter()
            .map(|id| (id, ContentAddressingSystem::new()))
            .collect();

        Self {
            graph: TemporalGraphDb::new(),
            ontology,
            class_stores,
            meta_cas: ContentAddressingSystem::new(),
            entity_class_index: HashMap::new(),
        }
    }

    /// Create with a custom clock (useful for testing).
    pub fn with_clock(ontology: Ontology, clock: Box<dyn Clock>) -> Self {
        let class_stores: HashMap<ClassId, ContentAddressingSystem> = ontology
            .concrete_classes()
            .into_iter()
            .map(|id| (id, ContentAddressingSystem::new()))
            .collect();

        Self {
            graph: TemporalGraphDb::with_clock(clock),
            ontology,
            class_stores,
            meta_cas: ContentAddressingSystem::new(),
            entity_class_index: HashMap::new(),
        }
    }

    // ---------------------------------------------------------------
    // Ontology access
    // ---------------------------------------------------------------

    pub fn ontology(&self) -> &Ontology {
        &self.ontology
    }

    /// Store the current ontology in the meta-CAS and return its ID.
    pub fn store_ontology(&mut self) -> Result<OntologyId, StorageError> {
        self.ontology.store(&mut self.meta_cas)
    }

    /// Direct access to a class's CAS partition.
    pub fn class_cas(&self, class: &ClassId) -> Option<&ContentAddressingSystem> {
        self.class_stores.get(class)
    }

    /// Get the class that an entity belongs to.
    pub fn entity_class(&self, id: &EntityId) -> Option<&ClassId> {
        self.entity_class_index.get(id)
    }

    // ---------------------------------------------------------------
    // Entity CRUD (ontology-aware)
    // ---------------------------------------------------------------

    /// Create an entity in the specified class.
    ///
    /// The class must exist in the ontology and must not be abstract.
    /// The entity snapshot is stored in the per-class CAS partition,
    /// and the entity record is delegated to the inner graph.
    pub fn create_entity(
        &mut self,
        class: &ClassId,
        properties: HashMap<String, PropertyValue>,
        author: &str,
        message: &str,
    ) -> Result<EntityId, StorageError> {
        // Validate class exists
        let class_def =
            self.ontology
                .classes
                .get(class)
                .ok_or_else(|| StorageError::InvalidInput {
                    detail: format!("class '{class}' not found in ontology"),
                })?;

        // Cannot instantiate abstract classes
        if class_def.is_abstract {
            return Err(StorageError::InvalidInput {
                detail: format!("cannot create entity of abstract class '{class}'"),
            });
        }

        // Store snapshot in the class-specific CAS partition
        let entity_type: EntityType = class.into();
        let snapshot_bytes = serde_json::to_vec(&crate::graph::entity::EntitySnapshot {
            entity_type: entity_type.clone(),
            properties: properties.clone(),
            version: 0,
            parent_hash: None,
            created_at: 0, // placeholder; the graph layer sets the real timestamp
        })
        .map_err(|e| StorageError::SerializationFailed {
            detail: e.to_string(),
        })?;

        let class_cas =
            self.class_stores
                .get_mut(class)
                .ok_or_else(|| StorageError::InternalError {
                    detail: format!("no CAS partition for class '{class}'"),
                })?;
        class_cas.store(snapshot_bytes)?;

        // Delegate entity record creation to the inner graph
        let entity_id = self
            .graph
            .create_entity(entity_type, properties, author, message)?;

        // Track class membership
        self.entity_class_index
            .insert(entity_id.clone(), class.clone());

        Ok(entity_id)
    }

    /// Get entities that are direct members of exactly this class.
    pub fn entities_in_class(&self, class: &ClassId) -> Result<Vec<EntityId>, StorageError> {
        let entity_type: EntityType = class.into();
        self.graph.entities_by_type(&entity_type)
    }

    /// Get entities of this class and all its subclasses.
    ///
    /// Resolves through the ontology hierarchy: queries each concrete
    /// descendant class and unions the results.
    pub fn entities_by_class(&self, class: &ClassId) -> Result<Vec<EntityId>, StorageError> {
        let leaf_classes = self.ontology.leaf_classes(class);
        let mut result = Vec::new();

        for leaf in &leaf_classes {
            let entity_type: EntityType = leaf.into();
            let ids = self.graph.entities_by_type(&entity_type)?;
            result.extend(ids);
        }

        Ok(result)
    }

    /// Retrieve an entity snapshot from the class-specific CAS partition.
    pub fn get_entity_snapshot_by_class(
        &self,
        class: &ClassId,
        hash: &ContentHash,
    ) -> Result<Option<EntitySnapshot>, StorageError> {
        let cas = match self.class_stores.get(class) {
            Some(cas) => cas,
            None => return Ok(None),
        };

        match cas.retrieve(hash)? {
            Some(bytes) => {
                let snapshot: EntitySnapshot = serde_json::from_slice(&bytes).map_err(|e| {
                    StorageError::DeserializationFailed {
                        detail: e.to_string(),
                    }
                })?;
                Ok(Some(snapshot))
            }
            None => Ok(None),
        }
    }

    // ---------------------------------------------------------------
    // Delegated graph operations
    // ---------------------------------------------------------------

    pub fn get_entity(
        &self,
        id: &EntityId,
    ) -> Result<Option<&crate::graph::entity::Entity>, StorageError> {
        self.graph.get_entity(id)
    }

    pub fn get_entity_snapshot(
        &self,
        id: &EntityId,
    ) -> Result<Option<EntitySnapshot>, StorageError> {
        self.graph.get_entity_snapshot(id)
    }

    pub fn update_entity(
        &mut self,
        id: &EntityId,
        properties: HashMap<String, PropertyValue>,
        author: &str,
        message: &str,
    ) -> Result<ContentHash, StorageError> {
        let new_hash = self
            .graph
            .update_entity(id, properties.clone(), author, message)?;

        // Also store the updated snapshot in the class-specific CAS
        if let Some(class) = self.entity_class_index.get(id)
            && let Some(class_cas) = self.class_stores.get_mut(class)
            && let Some(snapshot) = self.graph.get_entity_snapshot(id)?
        {
            let bytes =
                serde_json::to_vec(&snapshot).map_err(|e| StorageError::SerializationFailed {
                    detail: e.to_string(),
                })?;
            class_cas.store(bytes)?;
        }

        Ok(new_hash)
    }

    pub fn delete_entity(
        &mut self,
        id: &EntityId,
        author: &str,
        message: &str,
    ) -> Result<(), StorageError> {
        self.entity_class_index.remove(id);
        self.graph.delete_entity(id, author, message)
    }

    // ---------------------------------------------------------------
    // Relationship CRUD (delegated)
    // ---------------------------------------------------------------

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
        self.graph.create_relationship(
            relationship_type,
            source,
            target,
            properties,
            context_string,
            author,
            message,
        )
    }

    pub fn get_relationship(
        &self,
        id: &RelationshipId,
    ) -> Result<Option<&crate::graph::relationship::Relationship>, StorageError> {
        self.graph.get_relationship(id)
    }

    pub fn update_relationship(
        &mut self,
        id: &RelationshipId,
        properties: HashMap<String, PropertyValue>,
        author: &str,
        message: &str,
    ) -> Result<ContentHash, StorageError> {
        self.graph
            .update_relationship(id, properties, author, message)
    }

    pub fn delete_relationship(
        &mut self,
        id: &RelationshipId,
        author: &str,
        message: &str,
    ) -> Result<(), StorageError> {
        self.graph.delete_relationship(id, author, message)
    }

    // ---------------------------------------------------------------
    // Temporal queries (delegated)
    // ---------------------------------------------------------------

    pub fn entity_history(&self, id: &EntityId) -> Result<Vec<EntitySnapshot>, StorageError> {
        self.graph.entity_history(id)
    }

    pub fn entity_at_version(
        &self,
        id: &EntityId,
        version: u64,
    ) -> Result<Option<EntitySnapshot>, StorageError> {
        self.graph.entity_at_version(id, version)
    }

    pub fn entity_at_timestamp(
        &self,
        id: &EntityId,
        timestamp: Timestamp,
    ) -> Result<Option<EntitySnapshot>, StorageError> {
        self.graph.entity_at_timestamp(id, timestamp)
    }

    // ---------------------------------------------------------------
    // Traversal (delegated)
    // ---------------------------------------------------------------

    pub fn neighbors(
        &self,
        id: &EntityId,
        direction: Direction,
    ) -> Result<Vec<(RelationshipId, EntityId)>, StorageError> {
        self.graph.neighbors(id, direction)
    }

    pub fn traverse(&self, query: TraversalQuery) -> Result<TraversalResult, StorageError> {
        self.graph.traverse(query)
    }

    pub fn relationships_of(
        &self,
        id: &EntityId,
        direction: Direction,
        type_filter: Option<&RelationshipType>,
    ) -> Result<Vec<RelationshipId>, StorageError> {
        self.graph.relationships_of(id, direction, type_filter)
    }

    // ---------------------------------------------------------------
    // Commit log (delegated)
    // ---------------------------------------------------------------

    pub fn get_commit(&self, hash: &ContentHash) -> Result<Option<CommitData>, StorageError> {
        self.graph.get_commit(hash)
    }

    pub fn commit_log(&self) -> &[ContentHash] {
        self.graph.commit_log()
    }

    pub fn head_commit(&self) -> Option<&ContentHash> {
        self.graph.head_commit()
    }

    /// Access the inner graph directly (escape hatch).
    pub fn inner_graph(&self) -> &TemporalGraphDb {
        &self.graph
    }

    pub fn inner_graph_mut(&mut self) -> &mut TemporalGraphDb {
        &mut self.graph
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::class::{ClassDefinition, ClassId};

    fn animal_ontology() -> Ontology {
        let animal = ClassId::new("Animal");
        Ontology::new("test")
            .define_class(ClassDefinition::new(animal.clone()).set_abstract(true))
            .define_class(
                ClassDefinition::new(ClassId::new("Dog")).with_super_class(animal.clone()),
            )
            .define_class(ClassDefinition::new(ClassId::new("Cat")).with_super_class(animal))
    }

    #[test]
    fn creates_cas_per_concrete_class() {
        let db = OntologicalGraphDb::new(animal_ontology());
        // Dog and Cat get CAS partitions; Animal is abstract
        assert!(db.class_cas(&ClassId::new("Dog")).is_some());
        assert!(db.class_cas(&ClassId::new("Cat")).is_some());
        assert!(db.class_cas(&ClassId::new("Animal")).is_none());
    }

    #[test]
    fn create_entity_in_class() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Rex".into()))]
                .into_iter()
                .collect();

        let id = db
            .create_entity(&ClassId::new("Dog"), props, "test", "create Rex")
            .unwrap();

        // Entity exists in the graph
        assert!(db.get_entity(&id).unwrap().is_some());
        // Class membership tracked
        assert_eq!(db.entity_class(&id), Some(&ClassId::new("Dog")));
    }

    #[test]
    fn reject_abstract_class() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let result = db.create_entity(
            &ClassId::new("Animal"),
            HashMap::new(),
            "test",
            "should fail",
        );
        assert!(result.is_err());
    }

    #[test]
    fn reject_unknown_class() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let result = db.create_entity(
            &ClassId::new("Robot"),
            HashMap::new(),
            "test",
            "should fail",
        );
        assert!(result.is_err());
    }

    #[test]
    fn entities_in_class_direct() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let dog_props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Rex".into()))]
                .into_iter()
                .collect();
        let cat_props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Whiskers".into()))]
                .into_iter()
                .collect();

        db.create_entity(&ClassId::new("Dog"), dog_props, "test", "Rex")
            .unwrap();
        db.create_entity(&ClassId::new("Cat"), cat_props, "test", "Whiskers")
            .unwrap();

        let dogs = db.entities_in_class(&ClassId::new("Dog")).unwrap();
        assert_eq!(dogs.len(), 1);
        let cats = db.entities_in_class(&ClassId::new("Cat")).unwrap();
        assert_eq!(cats.len(), 1);
    }

    #[test]
    fn entities_by_class_with_hierarchy() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let dog_props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Rex".into()))]
                .into_iter()
                .collect();
        let cat_props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Whiskers".into()))]
                .into_iter()
                .collect();

        db.create_entity(&ClassId::new("Dog"), dog_props, "test", "Rex")
            .unwrap();
        db.create_entity(&ClassId::new("Cat"), cat_props, "test", "Whiskers")
            .unwrap();

        // Querying Animal (abstract) should return both Dog and Cat entities
        let animals = db.entities_by_class(&ClassId::new("Animal")).unwrap();
        assert_eq!(animals.len(), 2);
    }

    #[test]
    fn update_entity_updates_class_cas() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Rex".into()))]
                .into_iter()
                .collect();

        let id = db
            .create_entity(&ClassId::new("Dog"), props, "test", "create")
            .unwrap();

        let new_props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Rex II".into()))]
                .into_iter()
                .collect();
        db.update_entity(&id, new_props, "test", "rename").unwrap();

        let snapshot = db.get_entity_snapshot(&id).unwrap().unwrap();
        assert_eq!(
            snapshot.properties.get("name"),
            Some(&PropertyValue::String("Rex II".into()))
        );
    }

    #[test]
    fn delete_entity_cleans_up_index() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Rex".into()))]
                .into_iter()
                .collect();

        let id = db
            .create_entity(&ClassId::new("Dog"), props, "test", "create")
            .unwrap();

        assert!(db.entity_class(&id).is_some());
        db.delete_entity(&id, "test", "remove").unwrap();
        assert!(db.entity_class(&id).is_none());
    }

    #[test]
    fn relationship_between_classes() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let rex_id = db
            .create_entity(
                &ClassId::new("Dog"),
                [("name".into(), PropertyValue::String("Rex".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "Rex",
            )
            .unwrap();
        let whiskers_id = db
            .create_entity(
                &ClassId::new("Cat"),
                [("name".into(), PropertyValue::String("Whiskers".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "Whiskers",
            )
            .unwrap();

        let rel_id = db
            .create_relationship(
                RelationshipType::new("FRIENDS_WITH"),
                rex_id.clone(),
                whiskers_id,
                HashMap::new(),
                "ctx",
                "test",
                "friendship",
            )
            .unwrap();

        assert!(db.get_relationship(&rel_id).unwrap().is_some());
    }

    #[test]
    fn store_ontology_in_meta_cas() {
        let mut db = OntologicalGraphDb::new(animal_ontology());
        let id = db.store_ontology().unwrap();
        // Can load from meta_cas
        let loaded = Ontology::load(&db.meta_cas, &id).unwrap().unwrap();
        assert_eq!(loaded.name, "test");
    }
}
