use linda_autoconfigure_macros::{conditional_on_missing_component, conditional_on_property};

#[conditional_on_property(
    name = "LINDA_AUTOCONFIG_MACRO_INTEGRATION_DISABLED_7F91C2",
    having_value = "enabled"
)]
fn absent_property_removes_the_annotated_item() -> MissingTypeWhenGateIsDisabled {
    42
}

#[conditional_on_property(
    name = "LINDA_AUTOCONFIG_MACRO_INTEGRATION_DEFAULT_7F91C2",
    match_if_missing = true
)]
fn missing_property_can_enable_the_annotated_item() -> &'static str {
    "enabled by default"
}

#[conditional_on_missing_component(name = "linda-autoconfig-integration-absent-7f91c2")]
fn missing_component_keeps_the_fallback_item() -> &'static str {
    "fallback"
}

#[test]
fn conditional_attributes_keep_and_remove_items_as_configured() {
    assert_eq!(
        missing_property_can_enable_the_annotated_item(),
        "enabled by default"
    );
    assert_eq!(missing_component_keeps_the_fallback_item(), "fallback");
}
