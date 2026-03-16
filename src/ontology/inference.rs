use std::collections::{HashMap, HashSet};

use crate::error::StorageError;
use crate::graph::entity::EntityId;
use crate::graph::relationship::RelationshipType;
use crate::graph::traversal::Direction;

use super::Ontology;
use super::class::ClassId;
use super::db::OntologicalGraphDb;
use super::property::{
    DataPropertyDefinition, ObjectPropertyDefinition, PropertyCharacteristic, PropertyId,
};

/// Inference engine for ontology-based reasoning.
///
/// Provides hierarchy traversal, property inheritance, and relationship
/// inference (transitive, symmetric, inverse). Caches computed results
/// in memory for the lifetime of the engine instance.
pub struct InferenceEngine {
    ontology: Ontology,
    /// Cache: class -> all superclasses (transitive).
    superclass_cache: HashMap<ClassId, HashSet<ClassId>>,
    /// Cache: class -> all subclasses (transitive).
    subclass_cache: HashMap<ClassId, HashSet<ClassId>>,
}

impl InferenceEngine {
    pub fn new(ontology: Ontology) -> Self {
        Self {
            ontology,
            superclass_cache: HashMap::new(),
            subclass_cache: HashMap::new(),
        }
    }

    /// All transitive superclasses of the given class (cached).
    pub fn all_superclasses(&mut self, class: &ClassId) -> &HashSet<ClassId> {
        if !self.superclass_cache.contains_key(class) {
            let result = self.ontology.all_superclasses(class);
            self.superclass_cache.insert(class.clone(), result);
        }
        self.superclass_cache.get(class).unwrap()
    }

    /// All transitive subclasses of the given class (cached).
    pub fn all_subclasses(&mut self, class: &ClassId) -> &HashSet<ClassId> {
        if !self.subclass_cache.contains_key(class) {
            let result = self.ontology.all_subclasses(class);
            self.subclass_cache.insert(class.clone(), result);
        }
        self.subclass_cache.get(class).unwrap()
    }

    /// Check if `candidate` is a (transitive) subclass of `target`.
    pub fn is_subclass_of(&mut self, candidate: &ClassId, target: &ClassId) -> bool {
        if candidate == target {
            return true;
        }
        self.all_superclasses(candidate).contains(target)
    }

    /// Get all entities of a class including subclasses, resolved through
    /// the ontology hierarchy and unioned across CAS partitions.
    pub fn entities_by_class(
        &self,
        db: &OntologicalGraphDb,
        class: &ClassId,
    ) -> Result<Vec<EntityId>, StorageError> {
        db.entities_by_class(class)
    }

    /// Effective data properties for a class: own properties plus those
    /// inherited from all superclasses.
    pub fn effective_data_properties(
        &self,
        class: &ClassId,
    ) -> HashMap<PropertyId, &DataPropertyDefinition> {
        let supers = self.ontology.all_superclasses(class);
        let mut result = HashMap::new();

        for (prop_id, prop_def) in &self.ontology.data_properties {
            // Property applies if its domain includes this class or any superclass
            if prop_def.domain.contains(class) || prop_def.domain.iter().any(|d| supers.contains(d))
            {
                result.insert(prop_id.clone(), prop_def);
            }
        }

        result
    }

    /// Effective object properties for a class: own properties plus those
    /// inherited from all superclasses.
    pub fn effective_object_properties(
        &self,
        class: &ClassId,
    ) -> HashMap<PropertyId, &ObjectPropertyDefinition> {
        let supers = self.ontology.all_superclasses(class);
        let mut result = HashMap::new();

        for (prop_id, prop_def) in &self.ontology.object_properties {
            if prop_def.domain.contains(class) || prop_def.domain.iter().any(|d| supers.contains(d))
            {
                result.insert(prop_id.clone(), prop_def);
            }
        }

        result
    }

    /// Compute the transitive closure of a relationship for an entity.
    ///
    /// Given entity A and a transitive relationship type R:
    /// if A -R-> B and B -R-> C, then A -R-> C (transitively).
    /// Returns all entities reachable through transitive chains.
    pub fn transitive_closure(
        &self,
        db: &OntologicalGraphDb,
        entity: &EntityId,
        relationship_type: &RelationshipType,
    ) -> Result<HashSet<EntityId>, StorageError> {
        let mut visited = HashSet::new();
        let mut queue = vec![entity.clone()];

        while let Some(current) = queue.pop() {
            if !visited.insert(current.clone()) {
                continue;
            }

            let rel_ids =
                db.relationships_of(&current, Direction::Outgoing, Some(relationship_type))?;
            for rel_id in &rel_ids {
                if let Some(rel) = db.get_relationship(rel_id)?
                    && !visited.contains(&rel.target)
                {
                    queue.push(rel.target.clone());
                }
            }
        }

        // Remove the starting entity from results
        visited.remove(entity);
        Ok(visited)
    }

    /// Find symmetric inferences: for each A -R-> B where R is symmetric,
    /// return the implied B -R-> A pairs.
    ///
    /// Returns pairs (source, target) that should exist by symmetry but may
    /// not be explicitly stored.
    pub fn symmetric_inferences(
        &self,
        db: &OntologicalGraphDb,
        relationship_type: &RelationshipType,
    ) -> Result<Vec<(EntityId, EntityId)>, StorageError> {
        // Find the object property definition for this relationship type
        let is_symmetric = self.ontology.object_properties.values().any(|prop| {
            prop.relationship_type == relationship_type.as_str()
                && prop
                    .characteristics
                    .contains(&PropertyCharacteristic::Symmetric)
        });

        if !is_symmetric {
            return Ok(Vec::new());
        }

        let mut inferences = Vec::new();

        // For each class that could participate, check all entities
        for class_id in self.ontology.concrete_classes() {
            let entities = db.entities_in_class(&class_id)?;
            for entity_id in &entities {
                let rels =
                    db.relationships_of(entity_id, Direction::Outgoing, Some(relationship_type))?;
                for rel_id in &rels {
                    if let Some(rel) = db.get_relationship(rel_id)? {
                        // Check if the reverse relationship exists
                        let reverse_rels = db.relationships_of(
                            &rel.target,
                            Direction::Outgoing,
                            Some(relationship_type),
                        )?;
                        let has_reverse = reverse_rels.iter().any(|r_id| {
                            db.get_relationship(r_id)
                                .ok()
                                .flatten()
                                .is_some_and(|r| r.target == *entity_id)
                        });
                        if !has_reverse {
                            inferences.push((rel.target.clone(), entity_id.clone()));
                        }
                    }
                }
            }
        }

        Ok(inferences)
    }

    /// Find inverse inferences: for each A -R-> B where R has inverse S,
    /// return the implied B -S-> A pairs.
    pub fn inverse_inferences(
        &self,
        db: &OntologicalGraphDb,
        property_id: &PropertyId,
    ) -> Result<Vec<(EntityId, RelationshipType, EntityId)>, StorageError> {
        let prop_def = match self.ontology.object_properties.get(property_id) {
            Some(def) => def,
            None => return Ok(Vec::new()),
        };

        // Find InverseOf characteristic
        let inverse_prop_id = prop_def.characteristics.iter().find_map(|c| {
            if let PropertyCharacteristic::InverseOf(inv_id) = c {
                Some(inv_id.clone())
            } else {
                None
            }
        });

        let inverse_prop_id = match inverse_prop_id {
            Some(id) => id,
            None => return Ok(Vec::new()),
        };

        let inverse_def = match self.ontology.object_properties.get(&inverse_prop_id) {
            Some(def) => def,
            None => return Ok(Vec::new()),
        };

        let rel_type = RelationshipType::new(&prop_def.relationship_type);
        let inverse_rel_type = RelationshipType::new(&inverse_def.relationship_type);
        let mut inferences = Vec::new();

        for class_id in self.ontology.concrete_classes() {
            let entities = db.entities_in_class(&class_id)?;
            for entity_id in &entities {
                let rels = db.relationships_of(entity_id, Direction::Outgoing, Some(&rel_type))?;
                for rel_id in &rels {
                    if let Some(rel) = db.get_relationship(rel_id)? {
                        inferences.push((
                            rel.target.clone(),
                            inverse_rel_type.clone(),
                            entity_id.clone(),
                        ));
                    }
                }
            }
        }

        Ok(inferences)
    }

    /// Access the underlying ontology.
    pub fn ontology(&self) -> &Ontology {
        &self.ontology
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::entity::PropertyValue;
    use crate::ontology::DataPropertyDefinition;
    use crate::ontology::class::ClassDefinition;
    use crate::ontology::property::ObjectPropertyDefinition;
    use crate::ontology::{CardinalityConstraint, DataType};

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
            .define_data_property(
                DataPropertyDefinition::new(PropertyId::new("name"), "name", DataType::String)
                    .with_domain(animal.clone())
                    .with_cardinality(CardinalityConstraint::at_least(1)),
            )
            .define_object_property(
                ObjectPropertyDefinition::new(PropertyId::new("friendsWith"), "FRIENDS_WITH")
                    .with_domain(animal.clone())
                    .with_range(animal)
                    .with_characteristic(PropertyCharacteristic::Symmetric),
            )
    }

    #[test]
    fn cached_hierarchy() {
        let mut engine = InferenceEngine::new(animal_ontology());
        let supers = engine.all_superclasses(&ClassId::new("Dog"));
        assert!(supers.contains(&ClassId::new("Animal")));

        let subs = engine.all_subclasses(&ClassId::new("Animal"));
        assert!(subs.contains(&ClassId::new("Dog")));
        assert!(subs.contains(&ClassId::new("Cat")));
    }

    #[test]
    fn is_subclass_of_cached() {
        let mut engine = InferenceEngine::new(animal_ontology());
        assert!(engine.is_subclass_of(&ClassId::new("Dog"), &ClassId::new("Animal")));
        assert!(!engine.is_subclass_of(&ClassId::new("Animal"), &ClassId::new("Dog")));
        assert!(engine.is_subclass_of(&ClassId::new("Dog"), &ClassId::new("Dog")));
    }

    #[test]
    fn effective_data_properties_inherited() {
        let engine = InferenceEngine::new(animal_ontology());
        // "name" has domain Animal; Dog inherits it
        let props = engine.effective_data_properties(&ClassId::new("Dog"));
        assert!(props.contains_key(&PropertyId::new("name")));
    }

    #[test]
    fn effective_object_properties_inherited() {
        let engine = InferenceEngine::new(animal_ontology());
        let props = engine.effective_object_properties(&ClassId::new("Dog"));
        assert!(props.contains_key(&PropertyId::new("friendsWith")));
    }

    #[test]
    fn entities_by_class_through_engine() {
        let ont = animal_ontology();
        let engine = InferenceEngine::new(ont.clone());
        let mut db = OntologicalGraphDb::new(ont);

        db.create_entity(
            &ClassId::new("Dog"),
            [("name".into(), PropertyValue::String("Rex".into()))]
                .into_iter()
                .collect(),
            "test",
            "Rex",
        )
        .unwrap();

        db.create_entity(
            &ClassId::new("Cat"),
            [("name".into(), PropertyValue::String("Whiskers".into()))]
                .into_iter()
                .collect(),
            "test",
            "Whiskers",
        )
        .unwrap();

        let animals = engine
            .entities_by_class(&db, &ClassId::new("Animal"))
            .unwrap();
        assert_eq!(animals.len(), 2);
    }

    #[test]
    fn transitive_closure_basic() {
        let ont = Ontology::new("transitive_test")
            .define_class(ClassDefinition::new(ClassId::new("Node")))
            .define_object_property(
                ObjectPropertyDefinition::new(PropertyId::new("reachable"), "REACHABLE")
                    .with_domain(ClassId::new("Node"))
                    .with_range(ClassId::new("Node"))
                    .with_characteristic(PropertyCharacteristic::Transitive),
            );

        let mut db = OntologicalGraphDb::new(ont.clone());
        let engine = InferenceEngine::new(ont);

        let a = db
            .create_entity(
                &ClassId::new("Node"),
                [("name".into(), PropertyValue::String("A".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "A",
            )
            .unwrap();
        let b = db
            .create_entity(
                &ClassId::new("Node"),
                [("name".into(), PropertyValue::String("B".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "B",
            )
            .unwrap();
        let c = db
            .create_entity(
                &ClassId::new("Node"),
                [("name".into(), PropertyValue::String("C".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "C",
            )
            .unwrap();

        // A -> B -> C
        let rel_type = RelationshipType::new("REACHABLE");
        db.create_relationship(
            rel_type.clone(),
            a.clone(),
            b.clone(),
            HashMap::new(),
            "ctx",
            "test",
            "A->B",
        )
        .unwrap();
        db.create_relationship(
            rel_type.clone(),
            b,
            c.clone(),
            HashMap::new(),
            "ctx",
            "test",
            "B->C",
        )
        .unwrap();

        let reachable = engine.transitive_closure(&db, &a, &rel_type).unwrap();
        assert_eq!(reachable.len(), 2); // B and C
        assert!(reachable.contains(&c));
    }

    #[test]
    fn symmetric_inferences_detected() {
        let ont = animal_ontology();
        let mut db = OntologicalGraphDb::new(ont.clone());
        let engine = InferenceEngine::new(ont);

        let rex = db
            .create_entity(
                &ClassId::new("Dog"),
                [("name".into(), PropertyValue::String("Rex".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "Rex",
            )
            .unwrap();
        let whiskers = db
            .create_entity(
                &ClassId::new("Cat"),
                [("name".into(), PropertyValue::String("Whiskers".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "Whiskers",
            )
            .unwrap();

        // Only one direction: Rex -> Whiskers
        let rel_type = RelationshipType::new("FRIENDS_WITH");
        db.create_relationship(
            rel_type.clone(),
            rex,
            whiskers,
            HashMap::new(),
            "ctx",
            "test",
            "friendship",
        )
        .unwrap();

        let inferences = engine.symmetric_inferences(&db, &rel_type).unwrap();
        // Should infer the reverse: Whiskers -> Rex
        assert_eq!(inferences.len(), 1);
    }
}
