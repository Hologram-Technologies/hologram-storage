# Behavior: Temporal Knowledge Graph

## Scenario: Create and retrieve an entity

**Given** the temporal graph database is initialized
**When** an entity is created with type "Person" and properties {"name": "Alice", "age": 30}
**Then** a content-addressed EntityId is returned
**And** the entity can be retrieved by its ID
**And** the retrieved entity has type "Person" and version 0

## Scenario: Entity ID is content-addressed and deterministic

**Given** the temporal graph database is initialized
**When** an entity is created with type "Project" and properties {"name": "Alpha"}
**And** a second entity is created with the same type "Project" and same properties {"name": "Alpha"}
**Then** both calls return the same EntityId
**And** only one entity exists in the database (idempotent creation)

## Scenario: Entity snapshot is stored in CAS

**Given** an entity has been created with type "Document" and properties {"title": "Report"}
**When** the entity snapshot is retrieved
**Then** the snapshot has version 0
**And** the snapshot has no parent_hash (None)
**And** the snapshot properties match {"title": "Report"}

## Scenario: Update entity creates new version

**Given** an entity exists with type "Person" and properties {"name": "Alice"}
**When** the entity is updated with properties {"name": "Alice", "role": "Engineer"}
**Then** the entity version increments to 1
**And** the new snapshot's parent_hash points to the previous snapshot
**And** both the old and new snapshots are accessible in CAS

## Scenario: Create and retrieve a relationship

**Given** two entities exist: source (type "Person") and target (type "Company")
**When** a relationship is created with type "WORKS_AT" between source and target
**Then** a RelationshipId is returned
**And** the relationship can be retrieved by its ID
**And** the relationship source and target match the original entities

## Scenario: Relationship referential integrity

**Given** an entity exists with type "Person"
**When** a relationship is created referencing a non-existent target entity
**Then** an EntityNotFound error is returned
**And** no relationship is created

## Scenario: Delete entity cascades to relationships

**Given** entity A and entity B exist with a relationship "KNOWS" between them
**When** entity A is deleted
**Then** entity A is no longer retrievable
**And** the "KNOWS" relationship is no longer retrievable
**And** entity B still exists and is retrievable
**And** all snapshot data for A and the relationship remains in CAS

## Scenario: Every mutation creates a commit

**Given** the graph database has no commits
**When** an entity is created
**Then** the commit log has exactly one entry
**And** the commit contains a CreateEntity operation
**And** the commit is content-addressed and stored in CAS

## Scenario: Multiple relationships between same entities

**Given** entity A and entity B exist
**When** a "KNOWS" relationship is created from A to B
**And** a "MANAGES" relationship is created from A to B
**Then** both relationships exist with distinct RelationshipIds
**And** both are retrievable independently

## Scenario: Update a deleted entity fails

**Given** an entity was created and then deleted
**When** an update is attempted on the deleted entity
**Then** an EntityNotFound error is returned
**And** no new snapshot or commit is created
