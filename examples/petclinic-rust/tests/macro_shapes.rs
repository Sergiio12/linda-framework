use linda::component;
use linda::core::ApplicationContext;
use linda::data::Entity;
use linda::rest_controller;
use std::sync::Arc;

#[component]
struct TupleComponent(#[inject] Arc<String>, usize, #[inject] Vec<Arc<String>>);

#[component]
struct UnitComponent;

#[component]
struct NamedComponent {
    #[inject(name = "named_dependency")]
    dependency: Arc<String>,
}

#[component]
struct OptionalComponent {
    #[inject]
    missing: Option<Arc<u64>>,
    #[inject(name = "named_dependency")]
    named: Option<Arc<String>>,
    #[inject]
    all_strings: Vec<Arc<String>>,
    #[inject]
    no_numbers: Vec<Arc<u32>>,
}

#[rest_controller("api/v1/named/")]
struct NamedController {
    #[inject]
    dependency: Arc<String>,
    #[inject(name = "named_dependency")]
    named_dependency: Arc<String>,
    #[inject]
    optional_missing: Option<Arc<u64>>,
    #[inject]
    all_dependencies: Vec<Arc<String>>,
    #[inject]
    no_numbers: Vec<Arc<u32>>,
    label: String,
}

#[rest_controller("api/v1/tuple/")]
struct TupleController(#[inject] Arc<String>, usize);

#[derive(linda::Repository)]
struct DefaultTupleId(i64, String);

#[derive(linda::Repository)]
struct MarkedTupleId(String, #[id] u64);

#[derive(linda::Repository)]
struct GenericIdEntity<Id> {
    id: Id,
    label: String,
}

#[test]
fn component_and_controller_macros_support_named_tuple_and_unit_structs() {
    let context = ApplicationContext::default();
    context
        .register_arc(Arc::new("injected value".to_owned()))
        .expect("register injected dependency");
    context
        .register_named("named_dependency", "named value".to_owned())
        .expect("register named dependency");

    let component = TupleComponent::from_context(&context, 7).expect("tuple component");
    assert_eq!(component.0.as_str(), "injected value");
    assert_eq!(component.1, 7);
    assert_eq!(
        component
            .2
            .iter()
            .map(|dependency| dependency.as_str())
            .collect::<Vec<_>>(),
        vec!["injected value", "named value"]
    );
    UnitComponent::from_context(&context).expect("unit component");

    let named_component = NamedComponent::from_context(&context).expect("named component");
    assert_eq!(named_component.dependency.as_str(), "named value");

    let optional = OptionalComponent::from_context(&context).expect("optional component");
    assert!(optional.missing.is_none());
    assert_eq!(
        optional.named.expect("optional named dependency").as_str(),
        "named value"
    );
    assert_eq!(
        optional
            .all_strings
            .iter()
            .map(|dependency| dependency.as_str())
            .collect::<Vec<_>>(),
        vec!["injected value", "named value"]
    );
    assert!(optional.no_numbers.is_empty());

    let named =
        NamedController::from_context(&context, "clinic".to_owned()).expect("named controller");
    assert_eq!(named.dependency.as_str(), "injected value");
    assert_eq!(named.named_dependency.as_str(), "named value");
    assert!(named.optional_missing.is_none());
    assert_eq!(
        named
            .all_dependencies
            .iter()
            .map(|dependency| dependency.as_str())
            .collect::<Vec<_>>(),
        vec!["injected value", "named value"]
    );
    assert!(named.no_numbers.is_empty());
    assert_eq!(named.label, "clinic");
    assert_eq!(NamedController::LINDA_BASE_PATH, "api/v1/named/");

    let tuple = TupleController::from_context(&context, 11).expect("tuple controller");
    assert_eq!(tuple.0.as_str(), "injected value");
    assert_eq!(tuple.1, 11);
    assert_eq!(TupleController::LINDA_BASE_PATH, "api/v1/tuple/");
}

#[test]
fn repository_derive_uses_the_first_or_explicit_tuple_identifier() {
    let first_field_id = DefaultTupleId(42, "pet".to_owned());
    let marked_field_id = MarkedTupleId("pet".to_owned(), 99);

    assert_eq!(first_field_id.id(), 42);
    assert_eq!(first_field_id.1, "pet");
    assert_eq!(marked_field_id.id(), 99);
    assert_eq!(marked_field_id.0, "pet");
}

#[test]
fn repository_derive_supports_generic_identifier_types() {
    let entity = GenericIdEntity {
        id: 314_u64,
        label: "generic".to_owned(),
    };

    assert_eq!(entity.id(), 314);
    assert_eq!(entity.label, "generic");
}
