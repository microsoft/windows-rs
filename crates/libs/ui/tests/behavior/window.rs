use super::*;

#[test]
#[should_panic(expected = "a window must be the root of a view")]
fn windows_inside_a_view_are_rejected() {
    app(|_| {
        column()
            .child(button("Note"))
            .child(window(label("inner")))
            .into()
    });
}
