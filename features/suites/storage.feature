Feature: Storage primitives

  The storage primitives provide deterministic, reversible, and typed data operations.

  @HS-01 @build
  Scenario: Content-addressed storage returns deterministic hashes and exact retrieval
    Given a content-addressing store is initialized
    When the same bytes are stored twice
    Then both operations return the same content hash
    And retrieving the hash returns the original bytes

  @HS-02 @build
  Scenario: Native compression round-trips bytes without corruption
    Given the native compression codec is initialized
    When a byte sequence is compressed and decompressed
    Then the resulting bytes equal the input

  @HS-03 @build
  Scenario: The byte backend preserves values and reports key state
    Given an in-memory byte backend is initialized
    When a key and value are inserted
    Then the value can be retrieved and the key is reported as present

  @HS-04 @build
  Scenario: Blob storage assigns identifiers and retrieves the original bytes
    Given blob storage is initialized
    When a blob is stored
    Then its identifier retrieves the original bytes and size

  @HS-05 @build
  Scenario: Context metadata remains associated with its stored value
    Given a context database is initialized
    When a value is stored with metadata
    Then retrieving the value also returns that metadata

  @HS-06 @build
  Scenario: Type-generic storage supports typed insertion and retrieval
    Given typed storage is initialized for string keys and integer values
    When a typed value is inserted
    Then the value can be retrieved with its type intact

  @HS-13 @build
  Scenario: The serialization strategy is deterministic and reversible
    Given the serialization strategy is initialized
    When bytes are serialized twice and deserialized
    Then both serialized forms match and the bytes are restored

  @HS-14 @build
  Scenario: Storage errors expose stable categories and descriptive messages
    Given a recoverable storage error is constructed
    When its category and display text are inspected
    Then the category and message identify the failure

  @HS-18 @build
  Scenario: The content-addressing system is generic over a pluggable byte backend
    Given a content-addressing system built over an explicit backend
    When content is stored and retrieved through it
    Then the bytes round-trip and the store reports the content present
