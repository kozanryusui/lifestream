//! Physical input identifiers use Bevy reflection for preference serialization.
//!
//! Only the declared input type is registered for each field. Deserialization
//! rejects values that cannot reconstruct that type.

use bevy::reflect::{
    serde::{ReflectDeserializer, ReflectSerializer},
    FromReflect, GetTypeRegistration, Reflect, TypeRegistry,
};
use serde::{de::DeserializeSeed, Deserializer, Serialize, Serializer};

/// Serializes a reflected input identifier without depending on renderer serialization.
pub(super) fn serialize<T: Reflect + GetTypeRegistration, S: Serializer>(
    value: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut registry = TypeRegistry::default();
    registry.register::<T>();
    ReflectSerializer::new(value, &registry).serialize(serializer)
}

/// Reconstructs the expected input identifier from its reflected representation.
pub(super) fn deserialize<
    'de,
    T: Reflect + GetTypeRegistration + FromReflect,
    D: Deserializer<'de>,
>(
    deserializer: D,
) -> Result<T, D::Error> {
    let mut registry = TypeRegistry::default();
    registry.register::<T>();
    let value = ReflectDeserializer::new(&registry).deserialize(deserializer)?;
    T::from_reflect(value.as_ref())
        .ok_or_else(|| serde::de::Error::custom("invalid physical input identifier"))
}
