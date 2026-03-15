# Behavior: Graph Traversal

## Scenario: Neighbors in outgoing direction

**Given** entity A has outgoing relationships to entities B and C
**When** neighbors is called on A with direction Outgoing
**Then** the result contains B and C with their relationship IDs
**And** no other entities are returned

## Scenario: Neighbors in incoming direction

**Given** entities B and C have outgoing relationships to entity A
**When** neighbors is called on A with direction Incoming
**Then** the result contains B and C
**And** outgoing relationships from A are not included

## Scenario: Neighbors in both directions

**Given** entity A has outgoing to B and incoming from C
**When** neighbors is called on A with direction Both
**Then** the result contains both B and C

## Scenario: Traversal respects max_depth

**Given** a chain of entities A -> B -> C -> D
**When** traverse is called from A with max_depth = 2
**Then** the result includes A, B, and C
**And** D is not included in visited entities

## Scenario: Traversal with max_depth 0

**Given** entity A has outgoing relationships
**When** traverse is called from A with max_depth = 0
**Then** the result contains only entity A
**And** paths is empty

## Scenario: Traversal on cyclic graph

**Given** entities A -> B -> C -> A form a cycle
**When** traverse is called from A with max_depth = 10
**Then** the traversal terminates without infinite loop
**And** each entity appears at most once per path
**And** all three entities are in visited_entities

## Scenario: Traversal with relationship type filter

**Given** entity A has "KNOWS" relationship to B and "MANAGES" relationship to C
**When** traverse is called from A with relationship_filter = ["KNOWS"]
**Then** only B is reached
**And** C is not in visited_entities (beyond start)

## Scenario: Traversal with entity type filter

**Given** A (Person) -> B (Company) -> C (Person) -> D (Company)
**When** traverse is called from A with entity_type_filter = ["Person"]
**Then** the traversal only expands through Person entities
**And** B and D (Company type) are not expanded further

## Scenario: Relationships of an entity with type filter

**Given** entity A has relationships of types "KNOWS", "MANAGES", "KNOWS"
**When** relationships_of is called with type_filter = "KNOWS"
**Then** exactly 2 relationships are returned
**And** all have type "KNOWS"

## Scenario: Entities by type

**Given** the graph contains 3 Person entities and 2 Company entities
**When** entities_by_type is called with "Person"
**Then** exactly 3 EntityIds are returned

## Scenario: Traversal from non-existent entity

**Given** no entity exists with the given ID
**When** traverse is called on that ID
**Then** an EntityNotFound error is returned

## Scenario: Entity with no relationships

**Given** an isolated entity A with no relationships
**When** neighbors is called on A
**Then** an empty list is returned
**And** no error occurs
