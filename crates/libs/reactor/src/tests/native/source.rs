use super::*;

struct Page;
struct List<T, const SEPARATOR: char>(PhantomData<T>);

#[test]
fn label_lists_the_known_fields_in_order() {
    let kind = ObjectType::TextBlock;
    let at = Some((r"src\main.rs", 12, 9));
    assert_eq!(
        label_text(at, Some("app::Page"), kind, Some("app::Page")).unwrap(),
        r"v=1|at=src\main.rs:12:9|owner=Page|element=TextBlock|mounts=Page"
    );
    assert_eq!(
        label_text(at, None, kind, None).unwrap(),
        r"v=1|at=src\main.rs:12:9|element=TextBlock"
    );
    assert_eq!(
        label_text(None, Some("app::Page"), kind, None).unwrap(),
        "v=1|owner=Page|element=TextBlock"
    );
    assert_eq!(label_text(None, None, kind, None), None);
}

#[test]
fn label_escapes_separators() {
    let at = Some((r"src\100%|50%7C.rs", 1, 2));
    let owner = type_name::<List<Page, '|'>>();
    assert_eq!(
        label_text(at, Some(owner), ObjectType::Button, None).unwrap(),
        r"v=1|at=src\100%25%7C50%257C.rs:1:2|owner=List<Page, '%7C'>|element=Button"
    );
}

#[test]
fn component_names_drop_module_paths() {
    struct Local;

    assert_eq!(component_name(type_name::<Page>()), "Page");
    assert_eq!(component_name(type_name::<Local>()), "Local");
    assert_eq!(
        component_name(type_name::<List<Option<Page>, 'x'>>()),
        "List<Option<Page>, 'x'>"
    );
    assert_eq!(
        component_name(type_name::<[(Page, &str); 2]>()),
        "[(Page, &str); 2]"
    );
}

#[test]
fn views_record_their_component() {
    SOURCE_LABELS.set(true);
    let mut child = None;
    let page = render_with_owner(&Page, |_| {
        // A nested view leaves the outer component as the owner of what follows.
        render_with_owner(&List::<Page, 'x'>(PhantomData), |_| Border::new().into());
        let text = TextBlock::new();
        child = Some(View::from(text.clone()));
        Border::new().content(text).into()
    });
    let provider = render_with_owner(&Page, |_| {
        provide(
            &Context::new(0),
            1,
            provide(&Context::new(0), 1, Border::new()),
        )
    });
    let row = render_with_owner(&VirtualRow, |_| TextBlock::new().into());

    let label = |view: View| {
        let mut node = view.0;
        while let DeclaredNode::Provider(provider) = node {
            node = provider.child;
        }
        let declaration = node.object();
        declaration.origin.label(declaration.kind)
    };
    // This file is part of Reactor, so the labels have no line.
    let border = Some("v=1|owner=Page|element=Border|mounts=Page".to_string());
    assert_eq!(label(page), border);
    assert_eq!(label(provider), border);
    assert_eq!(
        label(child.unwrap()).unwrap(),
        "v=1|owner=Page|element=TextBlock"
    );
    assert_eq!(label(row), None);
    assert_eq!(label(TextBlock::new().into()), None);
}

#[test]
fn views_compare_equal_across_lines() {
    SOURCE_LABELS.set(true);
    let first = View::from(Border::new().content(TextBlock::new()));
    let second = View::from(Border::new().content(TextBlock::new()));
    assert_eq!(first, second);
    assert_ne!(first.0.object().origin, second.0.object().origin);
}

#[test]
fn only_app_files_give_a_line() {
    SOURCE_LABELS.set(true);
    assert!(!in_library(r"src\main.rs"));
    assert!(!in_library(r"crates\samples\reactor\counter\src\main.rs"));
    assert!(in_library(file!()));
    for control in [TextBlock::new(), TextBlock::default()] {
        let location = View::from(control).0.object().origin.0.unwrap().location;
        assert_eq!(location.file(), file!());
    }
    // The standard library calls a constructor that is passed as a value.
    let control = true.then(TextBlock::new).unwrap();
    let location = View::from(control).0.object().origin.0.unwrap().location;
    assert!(in_library(location.file()), "{location}");
    assert!(in_library(
        r"C:\rust\lib/rustlib/src/rust\library\core\src\option.rs"
    ));
}
