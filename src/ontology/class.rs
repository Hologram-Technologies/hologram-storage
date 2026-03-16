use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::graph::entity::EntityType;

/// Unique identifier for an ontological class.
///
/// Maps bidirectionally to `EntityType` so ontology-aware code
/// can interoperate with the underlying graph layer.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClassId(String);

impl std::fmt::Debug for ClassId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ClassId(\"{}\")", self.0)
    }
}

impl std::fmt::Display for ClassId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl ClassId {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// -- Bidirectional conversions with EntityType --

impl From<&ClassId> for EntityType {
    fn from(class_id: &ClassId) -> Self {
        EntityType::new(&class_id.0)
    }
}

impl From<&EntityType> for ClassId {
    fn from(entity_type: &EntityType) -> Self {
        ClassId::new(entity_type.as_str())
    }
}

/// Definition of an ontological class in the hierarchy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassDefinition {
    pub id: ClassId,
    /// Direct superclasses (rdfs:subClassOf).
    pub super_classes: HashSet<ClassId>,
    /// Human-readable label.
    pub label: Option<String>,
    /// Description / comment.
    pub comment: Option<String>,
    /// Abstract classes cannot have direct instances.
    /// Queries on abstract classes resolve through subclass hierarchy.
    pub is_abstract: bool,
}

impl ClassDefinition {
    /// Create a concrete (non-abstract) class with no superclasses.
    pub fn new(id: ClassId) -> Self {
        Self {
            id,
            super_classes: HashSet::new(),
            label: None,
            comment: None,
            is_abstract: false,
        }
    }

    pub fn with_super_class(mut self, parent: ClassId) -> Self {
        self.super_classes.insert(parent);
        self
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn with_comment(mut self, comment: impl Into<String>) -> Self {
        self.comment = Some(comment.into());
        self
    }

    pub fn set_abstract(mut self, is_abstract: bool) -> Self {
        self.is_abstract = is_abstract;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_id_equality() {
        let a = ClassId::new("Animal");
        let b = ClassId::new("Animal");
        assert_eq!(a, b);
    }

    #[test]
    fn class_id_inequality() {
        let a = ClassId::new("Dog");
        let b = ClassId::new("Cat");
        assert_ne!(a, b);
    }

    #[test]
    fn class_id_as_str() {
        let id = ClassId::new("Person");
        assert_eq!(id.as_str(), "Person");
    }

    #[test]
    fn class_id_display() {
        let id = ClassId::new("Vehicle");
        assert_eq!(format!("{id}"), "Vehicle");
    }

    #[test]
    fn class_id_to_entity_type() {
        let class_id = ClassId::new("Document");
        let entity_type: EntityType = (&class_id).into();
        assert_eq!(entity_type.as_str(), "Document");
    }

    #[test]
    fn entity_type_to_class_id() {
        let entity_type = EntityType::new("Document");
        let class_id: ClassId = (&entity_type).into();
        assert_eq!(class_id.as_str(), "Document");
    }

    #[test]
    fn roundtrip_conversion() {
        let original = ClassId::new("Widget");
        let entity_type: EntityType = (&original).into();
        let back: ClassId = (&entity_type).into();
        assert_eq!(original, back);
    }

    #[test]
    fn class_definition_builder() {
        let animal = ClassId::new("Animal");
        let dog = ClassDefinition::new(ClassId::new("Dog"))
            .with_super_class(animal.clone())
            .with_label("Dog")
            .with_comment("A domesticated canine")
            .set_abstract(false);

        assert_eq!(dog.id.as_str(), "Dog");
        assert!(dog.super_classes.contains(&animal));
        assert_eq!(dog.label.as_deref(), Some("Dog"));
        assert_eq!(dog.comment.as_deref(), Some("A domesticated canine"));
        assert!(!dog.is_abstract);
    }

    #[test]
    fn abstract_class() {
        let def = ClassDefinition::new(ClassId::new("Animal")).set_abstract(true);
        assert!(def.is_abstract);
    }

    #[test]
    fn multiple_superclasses() {
        let def = ClassDefinition::new(ClassId::new("FlyingFish"))
            .with_super_class(ClassId::new("Fish"))
            .with_super_class(ClassId::new("FlyingAnimal"));
        assert_eq!(def.super_classes.len(), 2);
    }

    #[test]
    fn serialization_roundtrip() {
        let def = ClassDefinition::new(ClassId::new("Cat"))
            .with_super_class(ClassId::new("Animal"))
            .with_label("Cat")
            .set_abstract(false);
        let json = serde_json::to_string(&def).unwrap();
        let restored: ClassDefinition = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.id, def.id);
        assert_eq!(restored.super_classes, def.super_classes);
        assert_eq!(restored.is_abstract, def.is_abstract);
    }
}
