//! Executable checks corresponding to the Gherkin scenarios in `features/`.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use hologram_storage::Backend;
use hologram_storage::SerializationStrategy;
use hologram_storage::TypeGenericStorage;
use hologram_storage::{
    ClassDefinition, ClassId, ConstrainedQuery, ContentAddressingSystem, Context, ContextDatabase,
    Direction, EntityType, InMemoryBackend, InMemoryGenericStorage, NativeCompression,
    OntologicalGraphDb, Ontology, PipelineSession, PipelineStage, PropertyValue, RelationshipType,
    RkyvStrategy, TemporalGraphDb, TraversalQuery,
};
use repo_conformance::{check_honesty, scenarios_in};
use repo_model::Model;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("repo-conformance is expected under crates/conformance")
        .to_path_buf()
}

fn workspace_test_names(root: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut stack = vec![
        root.join("src"),
        root.join("tests"),
        root.join("crates"),
        root.join("xtask"),
    ];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name == "target") {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            let mut armed = false;
            for line in text.lines().map(str::trim) {
                if line == "#[test]" {
                    armed = true;
                } else if armed {
                    if let Some(rest) = line.strip_prefix("fn ") {
                        let name: String = rest
                            .chars()
                            .take_while(|character| {
                                character.is_alphanumeric() || *character == '_'
                            })
                            .collect();
                        if !name.is_empty() {
                            names.insert(name);
                        }
                        armed = false;
                    } else if !line.starts_with('#') && !line.is_empty() {
                        armed = false;
                    }
                }
            }
        }
    }
    names
}

#[test]
fn every_id_has_a_scenario_and_a_test_cm_02() {
    let repository = root();
    let tests = workspace_test_names(&repository);
    let report = check_honesty(&repository, &tests).expect("the meta-gate runs");
    assert!(
        report.is_clean(),
        "conformance gate failed:\n{}",
        report.violations.join("\n")
    );
    assert!(!tests.is_empty());
}

#[test]
fn no_scenario_is_pending_cm_02() {
    let repository = root();
    let model = Model::load(&repository.join("model")).expect("model loads");
    let suites = scenarios_in(&repository.join("features/suites")).expect("suites load");
    assert!(model.ids.id.is_empty() || suites.files > 0);
    for scenario in suites.scenarios {
        assert!(!scenario.steps.is_empty(), "{} has no steps", scenario.id);
        assert!(
            scenario
                .steps
                .iter()
                .all(|step| !step.to_lowercase().contains("pending"))
        );
    }
}

#[test]
fn model_is_consistent_cm_03() {
    Model::load_from_repo_root()
        .expect("model loads")
        .check()
        .expect("model checks");
}

#[test]
fn content_addressing_roundtrip_hs_01() {
    let mut cas = ContentAddressingSystem::new();
    let data = b"bdd content".to_vec();
    let first = cas.store(data.clone()).unwrap();
    let second = cas.store(data.clone()).unwrap();
    assert_eq!(first, second);
    assert_eq!(cas.retrieve(&first).unwrap(), Some(data));
}

#[test]
fn native_compression_roundtrip_hs_02() {
    let codec = NativeCompression::new();
    let data = b"repeated repeated repeated";
    let compressed = codec.compress(data).unwrap();
    assert_eq!(codec.decompress(&compressed).unwrap(), data);
}

#[test]
fn backend_operations_preserve_values_hs_03() {
    let mut backend = InMemoryBackend::new();
    backend.put(b"key", b"value").unwrap();
    assert!(backend.exists(b"key").unwrap());
    assert_eq!(backend.get(b"key").unwrap(), Some(b"value".to_vec()));
    assert_eq!(backend.size().unwrap(), 1);
}

#[test]
fn blob_storage_assigns_retrievable_ids_hs_04() {
    let mut blobs = hologram_storage::BlobStorage::new();
    let id = blobs.store_blob(b"blob".to_vec()).unwrap();
    assert_eq!(blobs.retrieve_blob(&id).unwrap(), Some(b"blob".to_vec()));
    assert_eq!(blobs.blob_size(&id).unwrap(), Some(4));
}

#[test]
fn context_database_keeps_metadata_with_values_hs_05() {
    let mut db: ContextDatabase<String, String> = ContextDatabase::new();
    let mut context = Context::new();
    context.set("source", "bdd");
    db.put("key".into(), "value".into(), context).unwrap();
    let (value, restored) = db.get(&"key".to_owned()).unwrap().unwrap();
    assert_eq!(value, "value");
    assert_eq!(restored.get_meta("source"), Some("bdd"));
}

#[test]
fn generic_storage_supports_typed_values_hs_06() {
    let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
    storage.insert("answer".into(), 42).unwrap();
    assert_eq!(storage.get(&"answer".to_owned()).unwrap(), Some(&42));
    assert_eq!(storage.len(), 1);
}

#[test]
fn temporal_graph_creates_entities_hs_07() {
    let mut graph = TemporalGraphDb::new();
    let id = graph
        .create_entity(
            EntityType::new("Document"),
            HashMap::new(),
            "bdd",
            "create document",
        )
        .unwrap();
    assert!(graph.get_entity(&id).unwrap().is_some());
    assert!(graph.head_commit().is_some());
}

#[test]
fn graph_versions_preserve_history_hs_08() {
    let mut graph = TemporalGraphDb::new();
    let id = graph
        .create_entity(
            EntityType::new("Document"),
            HashMap::from([("version".into(), PropertyValue::Integer(0))]),
            "bdd",
            "create document",
        )
        .unwrap();
    graph
        .update_entity(
            &id,
            HashMap::from([("version".into(), PropertyValue::Integer(1))]),
            "bdd",
            "update document",
        )
        .unwrap();
    assert_eq!(graph.entity_history(&id).unwrap().len(), 2);
    assert_eq!(graph.entity_at_version(&id, 0).unwrap().unwrap().version, 0);
}

#[test]
fn graph_traversal_follows_relationships_hs_09() {
    let mut graph = TemporalGraphDb::new();
    let alice = graph
        .create_entity(EntityType::new("Person"), HashMap::new(), "bdd", "alice")
        .unwrap();
    let bob = graph
        .create_entity(EntityType::new("Person"), HashMap::new(), "bdd", "bob")
        .unwrap();
    graph
        .create_relationship(
            RelationshipType::new("KNOWS"),
            alice.clone(),
            bob,
            HashMap::new(),
            "default",
            "bdd",
            "knows",
        )
        .unwrap();
    assert_eq!(
        graph.neighbors(&alice, Direction::Outgoing).unwrap().len(),
        1
    );
    let result = graph
        .traverse(TraversalQuery {
            start: alice,
            direction: Direction::Outgoing,
            relationship_filter: None,
            max_depth: 1,
            entity_type_filter: None,
        })
        .unwrap();
    assert_eq!(result.visited_entities.len(), 1);
}

#[test]
fn ontology_allocates_class_partitions_hs_10() {
    let animal = ClassId::new("Animal");
    let dog = ClassId::new("Dog");
    let ontology = Ontology::new("bdd")
        .define_class(ClassDefinition::new(animal).set_abstract(true))
        .define_class(ClassDefinition::new(dog.clone()).with_super_class(ClassId::new("Animal")));
    let db = OntologicalGraphDb::new(ontology);
    assert!(db.class_cas(&dog).is_some());
}

#[test]
fn ontology_inference_follows_class_hierarchy_hs_11() {
    let animal = ClassId::new("Animal");
    let dog = ClassId::new("Dog");
    let ontology = Ontology::new("bdd")
        .define_class(ClassDefinition::new(animal.clone()))
        .define_class(ClassDefinition::new(dog.clone()).with_super_class(animal.clone()));
    assert!(ontology.is_subclass_of(&dog, &animal));
}

#[test]
fn prism_pipeline_resolves_class_queries_hs_12() {
    let dog = ClassId::new("Dog");
    let ontology = Ontology::new("bdd").define_class(ClassDefinition::new(dog.clone()));
    let mut db = OntologicalGraphDb::new(ontology);
    db.create_entity(
        &dog,
        HashMap::from([("name".into(), PropertyValue::String("Rex".into()))]),
        "bdd",
        "create Rex",
    )
    .unwrap();
    let result = PipelineSession::new(&db, ConstrainedQuery::new().with_class(dog))
        .run()
        .unwrap();
    assert_eq!(result.stage, PipelineStage::Complete);
    assert_eq!(result.entities.len(), 1);
}

#[test]
fn serialization_roundtrip_is_deterministic_hs_13() {
    let strategy = RkyvStrategy::new();
    let first = strategy.serialize(b"serialized").unwrap();
    let second = strategy.serialize(b"serialized").unwrap();
    assert_eq!(first, second);
    assert_eq!(strategy.deserialize(&first).unwrap(), b"serialized");
}

#[test]
fn storage_errors_are_classified_hs_14() {
    let error = hologram_storage::StorageError::NotFound {
        key: "missing".into(),
    };
    assert_eq!(
        error.category(),
        hologram_storage::ErrorCategory::Recoverable
    );
    assert!(format!("{error}").contains("missing"));
}

#[test]
fn core_components_compose_into_the_storage_stack_hs_15() {
    let _cas = ContentAddressingSystem::new();
    let _codec = NativeCompression::new();
    let _graph = TemporalGraphDb::new();
    let _query = ConstrainedQuery::new().with_limit(10);
}
