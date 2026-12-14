//! Integration test for the `ComponentMeta` derive macro.

use ecs::ComponentMeta;
use ecs_macros::ComponentMeta;

#[derive(Debug, Clone, ComponentMeta)]
pub struct TestComponent {
    pub health: f32,
    pub name: String,
    pub active: bool,
}

#[test]
fn test_derive_emits_type_name_and_field_names_in_declaration_order() {
    // The registry keys on type_name and the inspector renders fields in
    // this order, so both are the contract.
    assert_eq!(TestComponent::type_name(), "TestComponent");
    assert_eq!(TestComponent::field_names(), &["health", "name", "active"]);
}
