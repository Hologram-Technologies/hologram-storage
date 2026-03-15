use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::class::ClassId;

/// Unique identifier for an ontological property.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PropertyId(String);

impl PropertyId {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for PropertyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Data types for property ranges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DataType {
    String,
    Integer,
    Float,
    Boolean,
    Bytes,
    List(Box<DataType>),
    /// Accepts any value type.
    Any,
}

/// Cardinality constraint on a property.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardinalityConstraint {
    pub min: Option<u32>,
    pub max: Option<u32>,
}

impl CardinalityConstraint {
    pub fn unconstrained() -> Self {
        Self {
            min: None,
            max: None,
        }
    }

    pub fn exactly(n: u32) -> Self {
        Self {
            min: Some(n),
            max: Some(n),
        }
    }

    pub fn at_least(n: u32) -> Self {
        Self {
            min: Some(n),
            max: None,
        }
    }

    pub fn at_most(n: u32) -> Self {
        Self {
            min: None,
            max: Some(n),
        }
    }

    pub fn range(min: u32, max: u32) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
        }
    }
}

/// Behavioral characteristic of an object property.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PropertyCharacteristic {
    /// If (A rel B) and (B rel C), then (A rel C).
    Transitive,
    /// If (A rel B), then (B rel A).
    Symmetric,
    /// If (A rel B), then (B inverse_prop A).
    InverseOf(PropertyId),
    /// Each subject has at most one value.
    Functional,
    /// Each object is the value of at most one subject.
    InverseFunctional,
}

/// A data property maps entities to literal values (String, Integer, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataPropertyDefinition {
    pub id: PropertyId,
    /// Key used in entity `properties` HashMap.
    pub property_key: String,
    /// Classes this property applies to.
    pub domain: HashSet<ClassId>,
    /// Expected data type of the value.
    pub range: DataType,
    pub cardinality: CardinalityConstraint,
    /// Functional: at most one value per entity.
    pub is_functional: bool,
}

impl DataPropertyDefinition {
    pub fn new(id: PropertyId, property_key: impl Into<String>, range: DataType) -> Self {
        Self {
            id,
            property_key: property_key.into(),
            domain: HashSet::new(),
            range,
            cardinality: CardinalityConstraint::unconstrained(),
            is_functional: false,
        }
    }

    pub fn with_domain(mut self, class: ClassId) -> Self {
        self.domain.insert(class);
        self
    }

    pub fn with_cardinality(mut self, cardinality: CardinalityConstraint) -> Self {
        self.cardinality = cardinality;
        self
    }

    pub fn set_functional(mut self, functional: bool) -> Self {
        self.is_functional = functional;
        self
    }
}

/// An object property maps entities to other entities (relationships).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectPropertyDefinition {
    pub id: PropertyId,
    /// Relationship type label used in the graph layer.
    pub relationship_type: String,
    /// Source classes.
    pub domain: HashSet<ClassId>,
    /// Target classes.
    pub range: HashSet<ClassId>,
    pub cardinality: CardinalityConstraint,
    /// Behavioral characteristics (transitive, symmetric, etc.).
    pub characteristics: HashSet<PropertyCharacteristic>,
}

impl ObjectPropertyDefinition {
    pub fn new(id: PropertyId, relationship_type: impl Into<String>) -> Self {
        Self {
            id,
            relationship_type: relationship_type.into(),
            domain: HashSet::new(),
            range: HashSet::new(),
            cardinality: CardinalityConstraint::unconstrained(),
            characteristics: HashSet::new(),
        }
    }

    pub fn with_domain(mut self, class: ClassId) -> Self {
        self.domain.insert(class);
        self
    }

    pub fn with_range(mut self, class: ClassId) -> Self {
        self.range.insert(class);
        self
    }

    pub fn with_cardinality(mut self, cardinality: CardinalityConstraint) -> Self {
        self.cardinality = cardinality;
        self
    }

    pub fn with_characteristic(mut self, characteristic: PropertyCharacteristic) -> Self {
        self.characteristics.insert(characteristic);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_id_basics() {
        let id = PropertyId::new("name");
        assert_eq!(id.as_str(), "name");
        assert_eq!(format!("{id}"), "name");
    }

    #[test]
    fn data_type_list() {
        let list_of_ints = DataType::List(Box::new(DataType::Integer));
        let json = serde_json::to_string(&list_of_ints).unwrap();
        let restored: DataType = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, list_of_ints);
    }

    #[test]
    fn cardinality_constructors() {
        let c = CardinalityConstraint::exactly(1);
        assert_eq!(c.min, Some(1));
        assert_eq!(c.max, Some(1));

        let c = CardinalityConstraint::at_least(2);
        assert_eq!(c.min, Some(2));
        assert_eq!(c.max, None);

        let c = CardinalityConstraint::at_most(5);
        assert_eq!(c.min, None);
        assert_eq!(c.max, Some(5));

        let c = CardinalityConstraint::range(1, 3);
        assert_eq!(c.min, Some(1));
        assert_eq!(c.max, Some(3));
    }

    #[test]
    fn data_property_builder() {
        let prop = DataPropertyDefinition::new(PropertyId::new("name"), "name", DataType::String)
            .with_domain(ClassId::new("Person"))
            .with_cardinality(CardinalityConstraint::exactly(1))
            .set_functional(true);

        assert_eq!(prop.id.as_str(), "name");
        assert_eq!(prop.property_key, "name");
        assert!(prop.domain.contains(&ClassId::new("Person")));
        assert_eq!(prop.range, DataType::String);
        assert!(prop.is_functional);
        assert_eq!(prop.cardinality, CardinalityConstraint::exactly(1));
    }

    #[test]
    fn object_property_builder() {
        let prop = ObjectPropertyDefinition::new(PropertyId::new("friendsWith"), "FRIENDS_WITH")
            .with_domain(ClassId::new("Animal"))
            .with_range(ClassId::new("Animal"))
            .with_characteristic(PropertyCharacteristic::Symmetric);

        assert_eq!(prop.relationship_type, "FRIENDS_WITH");
        assert!(prop.domain.contains(&ClassId::new("Animal")));
        assert!(prop.range.contains(&ClassId::new("Animal")));
        assert!(
            prop.characteristics
                .contains(&PropertyCharacteristic::Symmetric)
        );
    }

    #[test]
    fn inverse_of_characteristic() {
        let prop = ObjectPropertyDefinition::new(PropertyId::new("parentOf"), "PARENT_OF")
            .with_characteristic(PropertyCharacteristic::InverseOf(PropertyId::new(
                "childOf",
            )));

        assert!(
            prop.characteristics
                .contains(&PropertyCharacteristic::InverseOf(PropertyId::new(
                    "childOf"
                )))
        );
    }

    #[test]
    fn data_property_serialization() {
        let prop = DataPropertyDefinition::new(PropertyId::new("age"), "age", DataType::Integer)
            .with_domain(ClassId::new("Person"));

        let json = serde_json::to_string(&prop).unwrap();
        let restored: DataPropertyDefinition = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.id, prop.id);
        assert_eq!(restored.range, prop.range);
    }

    #[test]
    fn object_property_serialization() {
        let prop = ObjectPropertyDefinition::new(PropertyId::new("knows"), "KNOWS")
            .with_characteristic(PropertyCharacteristic::Transitive)
            .with_characteristic(PropertyCharacteristic::Symmetric);

        let json = serde_json::to_string(&prop).unwrap();
        let restored: ObjectPropertyDefinition = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.characteristics.len(), 2);
    }
}
