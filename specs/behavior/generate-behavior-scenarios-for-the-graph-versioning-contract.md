# Behavior: Graph Versioning

## Scenario: Version chain for a new entity

**Given** an entity is created with type "Config" and properties {"env": "dev"}
**When** the entity history is queried
**Then** the history contains exactly one snapshot at version 0
**And** the snapshot has parent_hash = None

## Scenario: Version chain after multiple updates

**Given** an entity is created (version 0)
**When** the entity is updated three times
**Then** the entity version is 3
**And** entity_history returns 4 snapshots in chronological order (0, 1, 2, 3)
**And** each snapshot's parent_hash points to the previous version's hash

## Scenario: Query entity at specific version

**Given** an entity has been updated to version 3
**When** entity_at_version is called with version 1
**Then** the snapshot at version 1 is returned
**And** the snapshot properties match what was set at version 1

## Scenario: Query entity at specific timestamp

**Given** an entity was created at time T0 and updated at T1 and T2
**When** entity_at_timestamp is called with a timestamp between T1 and T2
**Then** the snapshot created at T1 is returned (most recent before target)

## Scenario: Query entity at timestamp before creation

**Given** an entity was created at time T0
**When** entity_at_timestamp is called with a timestamp before T0
**Then** None is returned

## Scenario: Version numbers are monotonically increasing

**Given** an entity is created
**When** it is updated 5 times
**Then** each snapshot in the history has version numbers 0, 1, 2, 3, 4, 5
**And** no version numbers are skipped or repeated

## Scenario: Commit log is append-only

**Given** 3 mutations have been performed (create, update, create)
**When** the commit log is queried
**Then** it contains exactly 3 entries
**And** each commit's parent_commit points to the previous one
**And** the first commit's parent_commit is None

## Scenario: Commit contains correct operations

**Given** an entity is created and then updated
**When** the first commit is retrieved
**Then** it contains a CreateEntity operation with the entity's ID and snapshot hash
**When** the second commit is retrieved
**Then** it contains an UpdateEntity operation with old_hash and new_hash

## Scenario: History of a deleted entity is preserved

**Given** an entity was created, updated twice, then deleted
**When** the commit log is inspected
**Then** all 4 commits exist (create, update, update, delete)
**And** the delete commit records the entity ID and last known hash

## Scenario: Query version that does not exist

**Given** an entity has been updated to version 2
**When** entity_at_version is called with version 5
**Then** a VersionNotFound error is returned
