pub mod certificate;
pub mod class;
pub mod db;
pub mod fiber;
pub mod inference;
pub mod pipeline;
pub mod property;
pub mod registry;
pub mod restriction;
pub mod session;
pub mod validation;

pub use certificate::{AttestationId, PipelineCertificate};
pub use class::{ClassDefinition, ClassId};
pub use db::OntologicalGraphDb;
pub use fiber::{BindingSet, BindingValue, FiberBudget, FiberId};
pub use inference::InferenceEngine;
pub use pipeline::{
    ConstrainedQuery, PipelineResult, PipelineSession, PipelineStage, QueryConstraint,
};
pub use property::{
    CardinalityConstraint, DataPropertyDefinition, DataType, ObjectPropertyDefinition,
    PropertyCharacteristic, PropertyId,
};
pub use registry::{Resolver, ResolverRegistry};
pub use restriction::{ClassRestriction, Restriction};
pub use session::{ComposedResult, SessionComposer};
pub use validation::{OntologyValidator, Violation, ViolationKind};

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::error::StorageError;
use crate::storage::content::{ContentAddressingSystem, ContentHash};

/// Content-addressed identifier for a stored ontology snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OntologyId(ContentHash);

impl OntologyId {
    pub fn from_hash(hash: ContentHash) -> Self {
        Self(hash)
    }

    pub fn as_hash(&self) -> &ContentHash {
        &self.0
    }
}

/// A complete ontology schema: classes, properties, restrictions.
///
/// Immutable once constructed. To evolve, call `evolve()` to create
/// a new version linked to the previous one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ontology {
    pub name: String,
    pub version: u64,
    /// Hash of the previous ontology version (None for version 0).
    pub parent_hash: Option<Vec<u8>>,
    pub classes: HashMap<ClassId, ClassDefinition>,
    pub data_properties: HashMap<PropertyId, DataPropertyDefinition>,
    pub object_properties: HashMap<PropertyId, ObjectPropertyDefinition>,
    pub restrictions: Vec<ClassRestriction>,
}

impl Ontology {
    /// Create a new empty ontology at version 0.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: 0,
            parent_hash: None,
            classes: HashMap::new(),
            data_properties: HashMap::new(),
            object_properties: HashMap::new(),
            restrictions: Vec::new(),
        }
    }

    // -- Builder methods --

    pub fn define_class(mut self, definition: ClassDefinition) -> Self {
        self.classes.insert(definition.id.clone(), definition);
        self
    }

    pub fn define_data_property(mut self, definition: DataPropertyDefinition) -> Self {
        self.data_properties
            .insert(definition.id.clone(), definition);
        self
    }

    pub fn define_object_property(mut self, definition: ObjectPropertyDefinition) -> Self {
        self.object_properties
            .insert(definition.id.clone(), definition);
        self
    }

    pub fn add_restriction(mut self, restriction: ClassRestriction) -> Self {
        self.restrictions.push(restriction);
        self
    }

    // -- CAS persistence --

    /// Serialize this ontology to JSON and store it in the given CAS.
    pub fn store(&self, cas: &mut ContentAddressingSystem) -> Result<OntologyId, StorageError> {
        let bytes = serde_json::to_vec(self).map_err(|e| StorageError::SerializationFailed {
            detail: e.to_string(),
        })?;
        let hash = cas.store(bytes)?;
        Ok(OntologyId::from_hash(hash))
    }

    /// Load an ontology from the CAS by its ID.
    pub fn load(
        cas: &ContentAddressingSystem,
        id: &OntologyId,
    ) -> Result<Option<Self>, StorageError> {
        match cas.retrieve(id.as_hash())? {
            Some(bytes) => {
                let ontology: Ontology = serde_json::from_slice(&bytes).map_err(|e| {
                    StorageError::DeserializationFailed {
                        detail: e.to_string(),
                    }
                })?;
                Ok(Some(ontology))
            }
            None => Ok(None),
        }
    }

    /// Create a new version of this ontology, linked to the current one via parent_hash.
    ///
    /// The caller should store the current version first (to get its hash),
    /// then modify the returned ontology and store it.
    pub fn evolve(&self, parent_id: &OntologyId) -> Self {
        Self {
            name: self.name.clone(),
            version: self.version + 1,
            parent_hash: Some(parent_id.as_hash().as_bytes().to_vec()),
            classes: self.classes.clone(),
            data_properties: self.data_properties.clone(),
            object_properties: self.object_properties.clone(),
            restrictions: self.restrictions.clone(),
        }
    }

    // -- Hierarchy queries --

    /// Detect cycles in the class hierarchy. Returns the first cycle found, if any.
    pub fn detect_cycle(&self) -> Option<Vec<ClassId>> {
        for class_id in self.classes.keys() {
            let mut visited = HashSet::new();
            let mut path = Vec::new();
            if self.dfs_cycle(class_id, &mut visited, &mut path) {
                return Some(path);
            }
        }
        None
    }

    fn dfs_cycle(
        &self,
        current: &ClassId,
        visited: &mut HashSet<ClassId>,
        path: &mut Vec<ClassId>,
    ) -> bool {
        if path.contains(current) {
            path.push(current.clone());
            return true;
        }
        if visited.contains(current) {
            return false;
        }
        visited.insert(current.clone());
        path.push(current.clone());

        if let Some(def) = self.classes.get(current) {
            for parent in &def.super_classes {
                if self.dfs_cycle(parent, visited, path) {
                    return true;
                }
            }
        }

        path.pop();
        false
    }

    /// Get all concrete (non-abstract) leaf classes that are equal to or
    /// descend from the given class.
    ///
    /// If the class itself is concrete and has no concrete subclasses
    /// that are more specific, it is included.
    pub fn leaf_classes(&self, class: &ClassId) -> HashSet<ClassId> {
        let descendants = self.all_subclasses(class);
        let mut candidates: HashSet<ClassId> = descendants
            .into_iter()
            .filter(|c| {
                self.classes
                    .get(c)
                    .map(|def| !def.is_abstract)
                    .unwrap_or(false)
            })
            .collect();

        // Include the class itself if it's concrete.
        if let Some(def) = self.classes.get(class)
            && !def.is_abstract
        {
            candidates.insert(class.clone());
        }

        candidates
    }

    /// BFS to find all (transitive) subclasses of the given class.
    pub fn all_subclasses(&self, class: &ClassId) -> HashSet<ClassId> {
        let mut result = HashSet::new();
        let mut queue = VecDeque::new();

        // Find direct children
        for (child_id, child_def) in &self.classes {
            if child_def.super_classes.contains(class) {
                queue.push_back(child_id.clone());
            }
        }

        while let Some(current) = queue.pop_front() {
            if result.insert(current.clone()) {
                for (child_id, child_def) in &self.classes {
                    if child_def.super_classes.contains(&current) && !result.contains(child_id) {
                        queue.push_back(child_id.clone());
                    }
                }
            }
        }

        result
    }

    /// BFS to find all (transitive) superclasses of the given class.
    pub fn all_superclasses(&self, class: &ClassId) -> HashSet<ClassId> {
        let mut result = HashSet::new();
        let mut queue = VecDeque::new();

        if let Some(def) = self.classes.get(class) {
            for parent in &def.super_classes {
                queue.push_back(parent.clone());
            }
        }

        while let Some(current) = queue.pop_front() {
            if result.insert(current.clone())
                && let Some(def) = self.classes.get(&current)
            {
                for parent in &def.super_classes {
                    if !result.contains(parent) {
                        queue.push_back(parent.clone());
                    }
                }
            }
        }

        result
    }

    /// Check if `candidate` is a (transitive) subclass of `target`.
    pub fn is_subclass_of(&self, candidate: &ClassId, target: &ClassId) -> bool {
        if candidate == target {
            return true;
        }
        self.all_superclasses(candidate).contains(target)
    }

    /// Get all non-abstract classes in this ontology.
    pub fn concrete_classes(&self) -> HashSet<ClassId> {
        self.classes
            .iter()
            .filter(|(_, def)| !def.is_abstract)
            .map(|(id, _)| id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animal_ontology() -> Ontology {
        let animal = ClassId::new("Animal");
        Ontology::new("test")
            .define_class(ClassDefinition::new(animal.clone()).set_abstract(true))
            .define_class(
                ClassDefinition::new(ClassId::new("Dog")).with_super_class(animal.clone()),
            )
            .define_class(
                ClassDefinition::new(ClassId::new("Cat")).with_super_class(animal.clone()),
            )
            .define_class(
                ClassDefinition::new(ClassId::new("Puppy")).with_super_class(ClassId::new("Dog")),
            )
    }

    #[test]
    fn ontology_construction() {
        let ont = animal_ontology();
        assert_eq!(ont.classes.len(), 4);
        assert!(ont.classes.contains_key(&ClassId::new("Animal")));
        assert!(ont.classes.contains_key(&ClassId::new("Dog")));
    }

    #[test]
    fn all_subclasses_of_animal() {
        let ont = animal_ontology();
        let subs = ont.all_subclasses(&ClassId::new("Animal"));
        assert!(subs.contains(&ClassId::new("Dog")));
        assert!(subs.contains(&ClassId::new("Cat")));
        assert!(subs.contains(&ClassId::new("Puppy")));
        assert_eq!(subs.len(), 3);
    }

    #[test]
    fn all_subclasses_of_dog() {
        let ont = animal_ontology();
        let subs = ont.all_subclasses(&ClassId::new("Dog"));
        assert!(subs.contains(&ClassId::new("Puppy")));
        assert_eq!(subs.len(), 1);
    }

    #[test]
    fn all_superclasses_of_puppy() {
        let ont = animal_ontology();
        let supers = ont.all_superclasses(&ClassId::new("Puppy"));
        assert!(supers.contains(&ClassId::new("Dog")));
        assert!(supers.contains(&ClassId::new("Animal")));
        assert_eq!(supers.len(), 2);
    }

    #[test]
    fn is_subclass_of_checks() {
        let ont = animal_ontology();
        assert!(ont.is_subclass_of(&ClassId::new("Puppy"), &ClassId::new("Animal")));
        assert!(ont.is_subclass_of(&ClassId::new("Dog"), &ClassId::new("Animal")));
        assert!(ont.is_subclass_of(&ClassId::new("Dog"), &ClassId::new("Dog"))); // reflexive
        assert!(!ont.is_subclass_of(&ClassId::new("Animal"), &ClassId::new("Dog")));
    }

    #[test]
    fn leaf_classes_of_animal() {
        let ont = animal_ontology();
        let leaves = ont.leaf_classes(&ClassId::new("Animal"));
        // Dog, Cat, Puppy are all concrete; Animal is abstract
        assert!(leaves.contains(&ClassId::new("Dog")));
        assert!(leaves.contains(&ClassId::new("Cat")));
        assert!(leaves.contains(&ClassId::new("Puppy")));
        assert!(!leaves.contains(&ClassId::new("Animal")));
    }

    #[test]
    fn leaf_classes_of_concrete() {
        let ont = animal_ontology();
        let leaves = ont.leaf_classes(&ClassId::new("Cat"));
        assert_eq!(leaves, HashSet::from([ClassId::new("Cat")]));
    }

    #[test]
    fn no_cycle() {
        let ont = animal_ontology();
        assert!(ont.detect_cycle().is_none());
    }

    #[test]
    fn detect_cycle_simple() {
        let ont = Ontology::new("cyclic")
            .define_class(
                ClassDefinition::new(ClassId::new("A")).with_super_class(ClassId::new("B")),
            )
            .define_class(
                ClassDefinition::new(ClassId::new("B")).with_super_class(ClassId::new("A")),
            );
        assert!(ont.detect_cycle().is_some());
    }

    #[test]
    fn concrete_classes() {
        let ont = animal_ontology();
        let concrete = ont.concrete_classes();
        assert_eq!(concrete.len(), 3);
        assert!(!concrete.contains(&ClassId::new("Animal")));
    }

    #[test]
    fn cas_store_and_load() {
        let mut cas = ContentAddressingSystem::new();
        let ont = animal_ontology();
        let id = ont.store(&mut cas).unwrap();
        let loaded = Ontology::load(&cas, &id).unwrap().unwrap();
        assert_eq!(loaded.name, "test");
        assert_eq!(loaded.classes.len(), 4);
    }

    #[test]
    fn evolve_ontology() {
        let mut cas = ContentAddressingSystem::new();
        let v0 = animal_ontology();
        let v0_id = v0.store(&mut cas).unwrap();

        let v1 = v0
            .evolve(&v0_id)
            .define_class(ClassDefinition::new(ClassId::new("Bird")));
        assert_eq!(v1.version, 1);
        assert!(v1.parent_hash.is_some());
        assert_eq!(v1.classes.len(), 5);

        let v1_id = v1.store(&mut cas).unwrap();
        let loaded = Ontology::load(&cas, &v1_id).unwrap().unwrap();
        assert_eq!(loaded.version, 1);
    }

    #[test]
    fn ontology_with_properties() {
        let ont = Ontology::new("props")
            .define_class(ClassDefinition::new(ClassId::new("Person")))
            .define_data_property(
                DataPropertyDefinition::new(PropertyId::new("name"), "name", DataType::String)
                    .with_domain(ClassId::new("Person"))
                    .with_cardinality(CardinalityConstraint::at_least(1)),
            )
            .define_object_property(
                ObjectPropertyDefinition::new(PropertyId::new("knows"), "KNOWS")
                    .with_domain(ClassId::new("Person"))
                    .with_range(ClassId::new("Person"))
                    .with_characteristic(PropertyCharacteristic::Symmetric),
            );

        assert_eq!(ont.data_properties.len(), 1);
        assert_eq!(ont.object_properties.len(), 1);
    }

    #[test]
    fn ontology_with_restrictions() {
        let ont = Ontology::new("restricted")
            .define_class(ClassDefinition::new(ClassId::new("Dog")))
            .add_restriction(ClassRestriction::new(
                ClassId::new("Dog"),
                Restriction::MinCardinality {
                    property: PropertyId::new("name"),
                    count: 1,
                },
            ));
        assert_eq!(ont.restrictions.len(), 1);
    }
}
