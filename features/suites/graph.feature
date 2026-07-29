Feature: Temporal graph

  The graph layer records immutable versions and traversable relationships.

  @HS-07 @build
  Scenario: The temporal graph creates entities and records a commit head
    Given a temporal graph is initialized
    When an entity is created
    Then the entity is retrievable and the graph has a commit head

  @HS-08 @build
  Scenario: Graph updates create versions while preserving entity history
    Given a temporal graph contains an entity
    When the entity is updated
    Then both the original and updated versions remain queryable

  @HS-09 @build
  Scenario: Graph traversal follows typed relationships from a starting entity
    Given a graph contains two related entities
    When an outgoing traversal starts at the first entity
    Then the second entity is returned at the expected depth
