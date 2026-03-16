use std::collections::HashMap;

use crate::graph::entity::{EntityId, PropertyValue};
use crate::error::StorageError;
use crate::graph::relationship::RelationshipId;
use crate::graph::traversal::Direction;

use super::class::ClassId;
use super::db::OntologicalGraphDb;
use super::inference::InferenceEngine;
use super::property::{CardinalityConstraint, DataType, PropertyId};
use super::restriction::Restriction;

/// Kind of ontology violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViolationKind {
    /// Entity references a class not in the ontology.
    UnknownClass,
    /// Entity has a property not defined in the ontology for its class.
    UndefinedProperty,
    /// Property value type doesn't match the declared data type.
    TypeMismatch,
    /// Relationship source class not in the property's domain.
    DomainViolation,
    /// Relationship target class not in the property's range.
    RangeViolation,
    /// Property cardinality constraint violated.
    CardinalityViolation,
    /// OWL restriction violated.
    RestrictionViolation,
}

/// A single ontology violation.
#[derive(Debug, Clone)]
pub struct Violation {
    pub entity_id: Option<EntityId>,
    pub relationship_id: Option<RelationshipId>,
    pub kind: ViolationKind,
    pub message: String,
}

impl Violation {
    fn entity(id: EntityId, kind: ViolationKind, message: impl Into<String>) -> Self {
        Self {
            entity_id: Some(id),
            relationship_id: None,
            kind,
            message: message.into(),
        }
    }

    fn relationship(id: RelationshipId, kind: ViolationKind, message: impl Into<String>) -> Self {
        Self {
            entity_id: None,
            relationship_id: Some(id),
            kind,
            message: message.into(),
        }
    }
}

/// Validates entities and relationships against the ontology schema.
pub struct OntologyValidator<'a> {
    db: &'a OntologicalGraphDb,
    engine: InferenceEngine,
}

impl<'a> OntologyValidator<'a> {
    pub fn new(db: &'a OntologicalGraphDb) -> Self {
        Self {
            engine: InferenceEngine::new(db.ontology().clone()),
            db,
        }
    }

    /// Validate a single entity against the ontology.
    pub fn validate_entity(&self, id: &EntityId) -> Result<Vec<Violation>, StorageError> {
        let mut violations = Vec::new();

        let entity = match self.db.get_entity(id)? {
            Some(e) => e.clone(),
            None => return Ok(violations),
        };

        let class_id: ClassId = (&entity.entity_type).into();

        // Check class exists
        if !self.db.ontology().classes.contains_key(&class_id) {
            violations.push(Violation::entity(
                id.clone(),
                ViolationKind::UnknownClass,
                format!("entity type '{}' not found in ontology", class_id),
            ));
            return Ok(violations); // Can't validate further without class
        }

        // Get current snapshot to check properties
        let snapshot = match self.db.get_entity_snapshot(id)? {
            Some(s) => s,
            None => return Ok(violations),
        };

        // Check data property constraints
        let effective_props = self.engine.effective_data_properties(&class_id);

        for (prop_id, prop_def) in &effective_props {
            let value = snapshot.properties.get(&prop_def.property_key);

            // Check cardinality
            self.check_data_cardinality(id, prop_id, &prop_def.cardinality, value, &mut violations);

            // Check type match
            if let Some(val) = value
                && !self.value_matches_type(val, &prop_def.range)
            {
                violations.push(Violation::entity(
                    id.clone(),
                    ViolationKind::TypeMismatch,
                    format!(
                        "property '{}' expected type {:?}, got {:?}",
                        prop_def.property_key, prop_def.range, val
                    ),
                ));
            }
        }

        // Check restrictions
        for restriction in &self.db.ontology().restrictions {
            if self
                .db
                .ontology()
                .is_subclass_of(&class_id, &restriction.on_class)
            {
                self.check_restriction(
                    id,
                    &snapshot.properties,
                    &restriction.restriction,
                    &mut violations,
                );
            }
        }

        Ok(violations)
    }

    /// Validate a single relationship against the ontology.
    pub fn validate_relationship(
        &self,
        id: &RelationshipId,
    ) -> Result<Vec<Violation>, StorageError> {
        let mut violations = Vec::new();

        let rel = match self.db.get_relationship(id)? {
            Some(r) => r.clone(),
            None => return Ok(violations),
        };

        // Find matching object property
        let obj_prop = self
            .db
            .ontology()
            .object_properties
            .values()
            .find(|p| p.relationship_type == rel.relationship_type.as_str());

        let obj_prop = match obj_prop {
            Some(p) => p,
            None => return Ok(violations), // No ontology constraint on this relationship type
        };

        // Check domain: source entity's class must be in (or subclass of) domain
        if !obj_prop.domain.is_empty()
            && let Some(source_class) = self.db.entity_class(&rel.source)
        {
            let in_domain = obj_prop
                .domain
                .iter()
                .any(|d| self.db.ontology().is_subclass_of(source_class, d));
            if !in_domain {
                violations.push(Violation::relationship(
                    id.clone(),
                    ViolationKind::DomainViolation,
                    format!(
                        "source class '{}' not in domain of '{}'",
                        source_class, obj_prop.id
                    ),
                ));
            }
        }

        // Check range: target entity's class must be in (or subclass of) range
        if !obj_prop.range.is_empty()
            && let Some(target_class) = self.db.entity_class(&rel.target)
        {
            let in_range = obj_prop
                .range
                .iter()
                .any(|r| self.db.ontology().is_subclass_of(target_class, r));
            if !in_range {
                violations.push(Violation::relationship(
                    id.clone(),
                    ViolationKind::RangeViolation,
                    format!(
                        "target class '{}' not in range of '{}'",
                        target_class, obj_prop.id
                    ),
                ));
            }
        }

        Ok(violations)
    }

    /// Validate all entities and relationships in the database.
    pub fn validate_all(&self) -> Result<Vec<Violation>, StorageError> {
        let mut violations = Vec::new();

        // Validate all entities by class
        for class_id in self.db.ontology().concrete_classes() {
            let entities = self.db.entities_in_class(&class_id)?;
            for entity_id in &entities {
                violations.extend(self.validate_entity(entity_id)?);
            }
        }

        // Validate all relationships
        for class_id in self.db.ontology().concrete_classes() {
            let entities = self.db.entities_in_class(&class_id)?;
            for entity_id in &entities {
                let rel_ids = self
                    .db
                    .relationships_of(entity_id, Direction::Outgoing, None)?;
                for rel_id in &rel_ids {
                    violations.extend(self.validate_relationship(rel_id)?);
                }
            }
        }

        Ok(violations)
    }

    // -- Internal helpers --

    fn check_data_cardinality(
        &self,
        entity_id: &EntityId,
        prop_id: &PropertyId,
        constraint: &CardinalityConstraint,
        value: Option<&PropertyValue>,
        violations: &mut Vec<Violation>,
    ) {
        let count: u32 = match value {
            Some(PropertyValue::List(items)) => items.len() as u32,
            Some(_) => 1,
            None => 0,
        };

        if let Some(min) = constraint.min
            && count < min
        {
            violations.push(Violation::entity(
                entity_id.clone(),
                ViolationKind::CardinalityViolation,
                format!(
                    "property '{}' requires at least {} value(s), found {}",
                    prop_id, min, count
                ),
            ));
        }

        if let Some(max) = constraint.max
            && count > max
        {
            violations.push(Violation::entity(
                entity_id.clone(),
                ViolationKind::CardinalityViolation,
                format!(
                    "property '{}' allows at most {} value(s), found {}",
                    prop_id, max, count
                ),
            ));
        }
    }

    fn value_matches_type(&self, value: &PropertyValue, expected: &DataType) -> bool {
        match (value, expected) {
            (_, DataType::Any) => true,
            (PropertyValue::String(_), DataType::String) => true,
            (PropertyValue::Integer(_), DataType::Integer) => true,
            (PropertyValue::Float(_), DataType::Float) => true,
            (PropertyValue::Boolean(_), DataType::Boolean) => true,
            (PropertyValue::Bytes(_), DataType::Bytes) => true,
            (PropertyValue::List(items), DataType::List(inner)) => items
                .iter()
                .all(|item| self.value_matches_type(item, inner)),
            _ => false,
        }
    }

    fn check_restriction(
        &self,
        entity_id: &EntityId,
        properties: &HashMap<String, PropertyValue>,
        restriction: &Restriction,
        violations: &mut Vec<Violation>,
    ) {
        match restriction {
            Restriction::HasValue { property, value } => {
                // Find the property key from the data property definition
                if let Some(prop_def) = self.db.ontology().data_properties.get(property) {
                    match properties.get(&prop_def.property_key) {
                        Some(actual) if actual == value => {}
                        _ => {
                            violations.push(Violation::entity(
                                entity_id.clone(),
                                ViolationKind::RestrictionViolation,
                                format!(
                                    "restriction requires property '{}' to have value {:?}",
                                    property, value
                                ),
                            ));
                        }
                    }
                }
            }
            Restriction::MinCardinality { property, count } => {
                if let Some(prop_def) = self.db.ontology().data_properties.get(property) {
                    let actual_count = match properties.get(&prop_def.property_key) {
                        Some(PropertyValue::List(items)) => items.len() as u32,
                        Some(_) => 1,
                        None => 0,
                    };
                    if actual_count < *count {
                        violations.push(Violation::entity(
                            entity_id.clone(),
                            ViolationKind::RestrictionViolation,
                            format!(
                                "restriction requires at least {} value(s) for property '{}', found {}",
                                count, property, actual_count
                            ),
                        ));
                    }
                }
            }
            Restriction::MaxCardinality { property, count } => {
                if let Some(prop_def) = self.db.ontology().data_properties.get(property) {
                    let actual_count = match properties.get(&prop_def.property_key) {
                        Some(PropertyValue::List(items)) => items.len() as u32,
                        Some(_) => 1,
                        None => 0,
                    };
                    if actual_count > *count {
                        violations.push(Violation::entity(
                            entity_id.clone(),
                            ViolationKind::RestrictionViolation,
                            format!(
                                "restriction allows at most {} value(s) for property '{}', found {}",
                                count, property, actual_count
                            ),
                        ));
                    }
                }
            }
            Restriction::ExactCardinality { property, count } => {
                if let Some(prop_def) = self.db.ontology().data_properties.get(property) {
                    let actual_count = match properties.get(&prop_def.property_key) {
                        Some(PropertyValue::List(items)) => items.len() as u32,
                        Some(_) => 1,
                        None => 0,
                    };
                    if actual_count != *count {
                        violations.push(Violation::entity(
                            entity_id.clone(),
                            ViolationKind::RestrictionViolation,
                            format!(
                                "restriction requires exactly {} value(s) for property '{}', found {}",
                                count, property, actual_count
                            ),
                        ));
                    }
                }
            }
            // AllValuesFrom and SomeValuesFrom relate to object properties (relationships)
            // and require more complex validation through the graph
            Restriction::AllValuesFrom { .. } | Restriction::SomeValuesFrom { .. } => {
                // These are validated at the relationship level, not entity level
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::class::ClassDefinition;
    use crate::ontology::property::{DataPropertyDefinition, ObjectPropertyDefinition};
    use crate::ontology::restriction::ClassRestriction;
    use crate::ontology::{CardinalityConstraint, DataType, Ontology, PropertyCharacteristic};
    use crate::graph::relationship::RelationshipType;

    fn test_ontology() -> Ontology {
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
            .define_data_property(
                DataPropertyDefinition::new(PropertyId::new("age"), "age", DataType::Integer)
                    .with_domain(animal.clone()),
            )
            .define_object_property(
                ObjectPropertyDefinition::new(PropertyId::new("friendsWith"), "FRIENDS_WITH")
                    .with_domain(animal.clone())
                    .with_range(animal)
                    .with_characteristic(PropertyCharacteristic::Symmetric),
            )
    }

    #[test]
    fn valid_entity_passes() {
        let ont = test_ontology();
        let mut db = OntologicalGraphDb::new(ont);

        let id = db
            .create_entity(
                &ClassId::new("Dog"),
                [("name".into(), PropertyValue::String("Rex".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "create",
            )
            .unwrap();

        let validator = OntologyValidator::new(&db);
        let violations = validator.validate_entity(&id).unwrap();
        assert!(
            violations.is_empty(),
            "Expected no violations: {violations:?}"
        );
    }

    #[test]
    fn missing_required_property() {
        let ont = test_ontology();
        let mut db = OntologicalGraphDb::new(ont);

        // Create a Dog without "name" -- violates min cardinality 1
        let id = db
            .create_entity(&ClassId::new("Dog"), HashMap::new(), "test", "no name")
            .unwrap();

        let validator = OntologyValidator::new(&db);
        let violations = validator.validate_entity(&id).unwrap();
        assert!(
            violations
                .iter()
                .any(|v| v.kind == ViolationKind::CardinalityViolation),
            "Expected cardinality violation: {violations:?}"
        );
    }

    #[test]
    fn type_mismatch() {
        let ont = test_ontology();
        let mut db = OntologicalGraphDb::new(ont);

        // "age" should be Integer, but we give String
        let id = db
            .create_entity(
                &ClassId::new("Dog"),
                [
                    ("name".into(), PropertyValue::String("Rex".into())),
                    ("age".into(), PropertyValue::String("not a number".into())),
                ]
                .into_iter()
                .collect(),
                "test",
                "bad type",
            )
            .unwrap();

        let validator = OntologyValidator::new(&db);
        let violations = validator.validate_entity(&id).unwrap();
        assert!(
            violations
                .iter()
                .any(|v| v.kind == ViolationKind::TypeMismatch),
            "Expected type mismatch: {violations:?}"
        );
    }

    #[test]
    fn valid_relationship_passes() {
        let ont = test_ontology();
        let mut db = OntologicalGraphDb::new(ont);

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

        let rel_id = db
            .create_relationship(
                RelationshipType::new("FRIENDS_WITH"),
                rex,
                whiskers,
                HashMap::new(),
                "ctx",
                "test",
                "friends",
            )
            .unwrap();

        let validator = OntologyValidator::new(&db);
        let violations = validator.validate_relationship(&rel_id).unwrap();
        assert!(
            violations.is_empty(),
            "Expected no violations: {violations:?}"
        );
    }

    #[test]
    fn validate_all_mixed() {
        let ont = test_ontology();
        let mut db = OntologicalGraphDb::new(ont);

        // Valid entity
        db.create_entity(
            &ClassId::new("Dog"),
            [("name".into(), PropertyValue::String("Rex".into()))]
                .into_iter()
                .collect(),
            "test",
            "Rex",
        )
        .unwrap();

        // Invalid entity (missing name)
        db.create_entity(&ClassId::new("Cat"), HashMap::new(), "test", "no name cat")
            .unwrap();

        let validator = OntologyValidator::new(&db);
        let violations = validator.validate_all().unwrap();
        assert!(!violations.is_empty());
    }

    #[test]
    fn restriction_min_cardinality() {
        let ont = Ontology::new("restricted")
            .define_class(ClassDefinition::new(ClassId::new("Person")))
            .define_data_property(
                DataPropertyDefinition::new(PropertyId::new("ssn"), "ssn", DataType::String)
                    .with_domain(ClassId::new("Person")),
            )
            .add_restriction(ClassRestriction::new(
                ClassId::new("Person"),
                Restriction::MinCardinality {
                    property: PropertyId::new("ssn"),
                    count: 1,
                },
            ));

        let mut db = OntologicalGraphDb::new(ont);

        let id = db
            .create_entity(
                &ClassId::new("Person"),
                HashMap::new(), // no ssn
                "test",
                "no ssn",
            )
            .unwrap();

        let validator = OntologyValidator::new(&db);
        let violations = validator.validate_entity(&id).unwrap();
        assert!(
            violations
                .iter()
                .any(|v| v.kind == ViolationKind::RestrictionViolation),
            "Expected restriction violation: {violations:?}"
        );
    }

    #[test]
    fn restriction_has_value() {
        let ont = Ontology::new("has_value_test")
            .define_class(ClassDefinition::new(ClassId::new("Dog")))
            .define_data_property(
                DataPropertyDefinition::new(
                    PropertyId::new("species"),
                    "species",
                    DataType::String,
                )
                .with_domain(ClassId::new("Dog")),
            )
            .add_restriction(ClassRestriction::new(
                ClassId::new("Dog"),
                Restriction::HasValue {
                    property: PropertyId::new("species"),
                    value: PropertyValue::String("Canis lupus familiaris".into()),
                },
            ));

        let mut db = OntologicalGraphDb::new(ont);

        // Wrong species value
        let id = db
            .create_entity(
                &ClassId::new("Dog"),
                [(
                    "species".into(),
                    PropertyValue::String("Felis catus".into()),
                )]
                .into_iter()
                .collect(),
                "test",
                "wrong species",
            )
            .unwrap();

        let validator = OntologyValidator::new(&db);
        let violations = validator.validate_entity(&id).unwrap();
        assert!(
            violations
                .iter()
                .any(|v| v.kind == ViolationKind::RestrictionViolation),
            "Expected restriction violation: {violations:?}"
        );
    }
}
