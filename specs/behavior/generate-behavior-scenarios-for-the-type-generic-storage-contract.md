# Behavior: Type Generic Storage Contract

## Scenario: Store and retrieve typed data successfully

**Given** a type-generic storage instance is initialized
**And** a serializable data structure is available
**When** the data is stored with a unique key
**And** the same key is used to retrieve the data
**Then** the retrieved data matches the original data
**And** the data type is preserved correctly

## Scenario: Store multiple types with different keys

**Given** a type-generic storage instance is initialized
**When** different data types are stored with unique keys
**And** each key is used to retrieve its corresponding data
**Then** each retrieved value matches its original data and type
**And** no type confusion occurs between stored values

## Scenario: Overwrite existing key with same type

**Given** a type-generic storage instance contains data for a key
**When** new data of the same type is stored with the existing key
**And** the key is used to retrieve the data
**Then** the retrieved data matches the new data
**And** the old data is completely replaced

## Scenario: Overwrite existing key with different type

**Given** a type-generic storage instance contains data of one type for a key
**When** data of a different type is stored with the same key
**And** the key is used to retrieve the data with the new type
**Then** the retrieved data matches the new data and type
**And** the previous type information is completely replaced

## Scenario: Retrieve non-existent key

**Given** a type-generic storage instance is initialized
**When** a retrieve operation is attempted with a non-existent key
**Then** an appropriate "key not found" error is returned
**And** no data corruption occurs in the storage

## Scenario: Retrieve with wrong type annotation

**Given** a type-generic storage instance contains data of one type
**When** the same key is used to retrieve data with a different type annotation
**Then** a type mismatch error is returned
**And** the original stored data remains unchanged

## Scenario: Store unsupported data type

**Given** a type-generic storage instance is initialized
**When** an attempt is made to store data that doesn't implement required traits
**Then** a compilation error prevents the invalid operation
**And** the storage remains in a valid state

## Scenario: Handle serialization failure during storage

**Given** a type-generic storage instance is initialized
**When** data that fails to serialize is stored
**Then** a serialization error is returned
**And** the storage state remains unchanged
**And** no partial data is written

## Scenario: Handle deserialization failure during retrieval

**Given** a type-generic storage instance contains corrupted data
**When** a retrieve operation is attempted
**Then** a deserialization error is returned
**And** the corrupted data is identified clearly in the error

## Scenario: Clear all stored data

**Given** a type-generic storage instance contains multiple key-value pairs
**When** a clear operation is performed
**Then** all stored data is removed
**And** subsequent retrieve operations return "key not found" errors
**And** the storage is ready for new data

## Scenario: Check key existence

**Given** a type-generic storage instance with some stored data
**When** existence is checked for both existing and non-existing keys
**Then** correct boolean values are returned for each case
**And** no data is modified during the check operations