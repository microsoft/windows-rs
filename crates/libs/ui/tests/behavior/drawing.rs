use super::*;

#[test]
fn named_drawings_are_exposed_as_images_with_values() {
    let harness = flag(|_| {
        column()
            .child(
                drawing(|_| {})
                    .name("CPU")
                    .value("42%")
                    .id("chart")
                    .height(Length::Fixed(10.0)),
            )
            .child(drawing(|_| {}).id("plain").height(Length::Fixed(10.0)))
            .into()
    });
    let exposed: Vec<_> = harness
        .find_all(&Query::matching("an automation id", |found| {
            found.automation_id().is_some()
        }))
        .iter()
        .map(|found| {
            (
                found.automation_id().unwrap().to_string(),
                found.role(),
                found.name().to_string(),
                found.value().map(str::to_string),
            )
        })
        .collect();
    assert_eq!(
        exposed,
        [(
            "chart".to_string(),
            Some(Role::Image),
            "CPU".to_string(),
            Some("42%".to_string())
        )]
    );
}
