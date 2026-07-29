Feature: Ontology and resolution

  The ontology layer partitions classes and resolves constrained graph queries.

  @HS-10 @build
  Scenario: Concrete ontology classes receive independent CAS partitions
    Given an ontology has an abstract parent and a concrete child class
    When an ontological graph database is initialized
    Then the concrete class has a CAS partition

  @HS-11 @build
  Scenario: Ontology inference recognizes transitive subclass relationships
    Given an ontology has a child class and a parent class
    When subclass inference is requested
    Then the child is recognized as a subclass of the parent

  @HS-12 @build
  Scenario: The Prism pipeline resolves a constrained class query to completion
    Given an ontological graph contains an entity of a concrete class
    When a constrained class query is run through Prism
    Then the pipeline reaches the complete stage with that entity

  @HS-15 @build
  Scenario: The storage, codec, graph, and query layers compose as one stack
    Given the core storage components are available
    When they are constructed together
    Then the complete storage stack is constructible
