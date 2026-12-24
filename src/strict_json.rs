// Import the deserialize traits - Purpose: Build a value while watching for repeats
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
// Import the value types - Purpose: The parsed form
use serde_json::{Map, Number, Value};

// Define the wrapper type - Purpose: A value that was read with the repeated key rule
struct StrictValue(Value);

// Implement deserialization - Purpose: Hook our visitor into serde
impl<'de> Deserialize<'de> for StrictValue {
    // Define the deserialize function - Purpose: Accept any JSON value
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Visit the value - Purpose: The visitor checks every object
        deserializer.deserialize_any(StrictVisitor).map(StrictValue)
    }
}

// Define the visitor type - Purpose: Holds no state
struct StrictVisitor;

// Implement the visitor - Purpose: One method per JSON kind
impl<'de> Visitor<'de> for StrictVisitor {
    // Name the produced type - Purpose: A JSON value
    type Value = Value;
    // Define the expectation text - Purpose: Used in error messages
    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { formatter.write_str("a JSON value") }
    // Define the boolean case - Purpose: Keep it
    fn visit_bool<E>(self, value: bool) -> Result<Value, E> { Ok(Value::Bool(value)) }
    // Define the signed number case - Purpose: Keep it
    fn visit_i64<E>(self, value: i64) -> Result<Value, E> { Ok(value.into()) }
    // Define the unsigned number case - Purpose: Keep it
    fn visit_u64<E>(self, value: u64) -> Result<Value, E> { Ok(value.into()) }
    // Define the decimal case - Purpose: Refuse numbers JSON cannot hold
    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> { Number::from_f64(value).map(Value::Number).ok_or_else(|| E::custom("number out of range")) }
    // Define the text case - Purpose: Keep it
    fn visit_str<E>(self, value: &str) -> Result<Value, E> { Ok(Value::String(value.to_string())) }
    // Define the null case - Purpose: Keep it
    fn visit_unit<E>(self) -> Result<Value, E> { Ok(Value::Null) }
    // Define the list case - Purpose: Read every item with the same rule
    fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        // Start an empty list - Purpose: Items are added in order
        let mut items = Vec::new();
        // Loop over the items - Purpose: Until the list ends
        while let Some(item) = access.next_element::<StrictValue>()? { items.push(item.0); }
        // Return the list - Purpose: Complete
        Ok(Value::Array(items))
    }
    // Define the object case - Purpose: This is where repeats are refused
    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        // Start an empty object - Purpose: Keys are added as read
        let mut object = Map::new();
        // Loop over the pairs - Purpose: Until the object ends
        while let Some(key) = access.next_key::<String>()? {
            // Read the value - Purpose: With the same rule
            let value = access.next_value::<StrictValue>()?.0;
            // Refuse a repeat - Purpose: Two answers for one name cannot both be trusted
            if object.insert(key.clone(), value).is_some() { return Err(de::Error::custom(format!("repeated key \"{key}\""))); }
        }
        // Return the object - Purpose: Complete
        Ok(Value::Object(object))
    }
}

// Define a function called strict_json_parse with parameter bytes - Purpose: Parse one document and refuse repeated keys
pub fn strict_json_parse(bytes: &[u8]) -> Result<Value, String> {
    // Parse with the strict wrapper - Purpose: The library also limits nesting depth and refuses trailing text
    serde_json::from_slice::<StrictValue>(bytes).map(|parsed| parsed.0).map_err(|error| error.to_string())
}
