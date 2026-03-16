use serde::{Deserialize, Serialize};

use super::class::ClassId;
use super::property::PropertyId;
use crate::graph::entity::PropertyValue;

/// A restriction applied to a specific class.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassRestriction {
    /// The class this restriction applies to.
    pub on_class: ClassId,
    /// The restriction itself.
    pub restriction: Restriction,
}

/// OWL-inspired restriction types.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Restriction {
    /// All values of the property must be instances of the given class.
    /// (owl:allValuesFrom)
    AllValuesFrom {
        property: PropertyId,
        target_class: ClassId,
    },
    /// At least one value of the property must be an instance of the given class.
    /// (owl:someValuesFrom)
    SomeValuesFrom {
        property: PropertyId,
        target_class: ClassId,
    },
    /// The property must have exactly the given value.
    /// (owl:hasValue)
    HasValue {
        property: PropertyId,
        value: PropertyValue,
    },
    /// Minimum number of values for the property.
    /// (owl:minCardinality)
    MinCardinality { property: PropertyId, count: u32 },
    /// Maximum number of values for the property.
    /// (owl:maxCardinality)
    MaxCardinality { property: PropertyId, count: u32 },
    /// Exact number of values for the property.
    /// (owl:cardinality)
    ExactCardinality { property: PropertyId, count: u32 },
}

impl ClassRestriction {
    pub fn new(on_class: ClassId, restriction: Restriction) -> Self {
        Self {
            on_class,
            restriction,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_values_from() {
        let r = ClassRestriction::new(
            ClassId::new("Dog"),
            Restriction::AllValuesFrom {
                property: PropertyId::new("owner"),
                target_class: ClassId::new("Person"),
            },
        );
        assert_eq!(r.on_class, ClassId::new("Dog"));
        assert!(matches!(r.restriction, Restriction::AllValuesFrom { .. }));
    }

    #[test]
    fn some_values_from() {
        let r = Restriction::SomeValuesFrom {
            property: PropertyId::new("livesIn"),
            target_class: ClassId::new("City"),
        };
        assert!(matches!(r, Restriction::SomeValuesFrom { .. }));
    }

    #[test]
    fn has_value() {
        let r = Restriction::HasValue {
            property: PropertyId::new("species"),
            value: PropertyValue::String("Canis lupus familiaris".into()),
        };
        assert!(matches!(r, Restriction::HasValue { .. }));
    }

    #[test]
    fn cardinality_variants() {
        let min = Restriction::MinCardinality {
            property: PropertyId::new("name"),
            count: 1,
        };
        let max = Restriction::MaxCardinality {
            property: PropertyId::new("name"),
            count: 3,
        };
        let exact = Restriction::ExactCardinality {
            property: PropertyId::new("ssn"),
            count: 1,
        };
        assert!(matches!(min, Restriction::MinCardinality { count: 1, .. }));
        assert!(matches!(max, Restriction::MaxCardinality { count: 3, .. }));
        assert!(matches!(
            exact,
            Restriction::ExactCardinality { count: 1, .. }
        ));
    }

    #[test]
    fn serialization_roundtrip() {
        let cr = ClassRestriction::new(
            ClassId::new("Person"),
            Restriction::ExactCardinality {
                property: PropertyId::new("ssn"),
                count: 1,
            },
        );
        let json = serde_json::to_string(&cr).unwrap();
        let restored: ClassRestriction = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.on_class, cr.on_class);
    }
}
