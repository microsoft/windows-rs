use super::*;

struct Shell;
struct Page;

/// Plans updates and records the origin the adapter would last publish for each object.
struct Published {
    runtime: Runtime,
    origins: HashMap<ObjectId, Origin>,
}

impl Published {
    fn mount(view: View) -> (Self, ObjectId) {
        let mut published = Self {
            runtime: Runtime::new(SharedWinUiAdapter::default()),
            origins: HashMap::new(),
        };
        let mut mutations = Vec::new();
        let root = Planner {
            retained: &mut published.runtime.graph,
            mutations: &mut mutations,
            references: &mut Vec::new(),
            virtual_refreshes: None,
        }
        .mount(&view.0.object());
        published.record(&mutations);
        (published, root)
    }

    fn update(&mut self, object: ObjectId, view: View) -> Vec<Mutation> {
        let mutations = self.runtime.plan_subtree_update(object, view).mutations;
        self.record(&mutations);
        mutations
    }

    fn record(&mut self, mutations: &[Mutation]) {
        for mutation in mutations {
            if let Mutation::Create { object, origin, .. }
            | Mutation::Replace { object, origin, .. }
            | Mutation::SetOrigin { object, origin, .. } = mutation
            {
                self.origins.insert(*object, *origin);
            }
        }
    }

    fn only_child(&self, parent: ObjectId) -> ObjectId {
        let relation = self.runtime.graph.relation(parent, RelationId::Content);
        let Some(RetainedRelationValue::One(Some(child))) = relation.map(|owned| &owned.value)
        else {
            panic!("{parent:?} has no child");
        };
        *child
    }
}

fn origin(view: &View) -> Origin {
    let DeclaredNode::Object(declaration) = &view.0 else {
        panic!("not a control");
    };
    declaration.origin
}

#[test]
fn reused_control_takes_the_line_that_now_describes_it() {
    SOURCE_LABELS.set(true);
    let loading = render_with_owner(&Page, |_| TextBlock::new().text("a").into());
    let same_text = render_with_owner(&Page, |_| TextBlock::new().text("a").into());
    let new_text = render_with_owner(&Page, |_| TextBlock::new().text("b").into());
    let expected = [&loading, &same_text, &new_text].map(origin);
    assert_ne!(expected[0], expected[1]);

    let (mut published, control) = Published::mount(loading);
    assert_eq!(published.origins[&control], expected[0]);

    let mutations = published.update(control, same_text);
    assert_eq!(published.origins[&control], expected[1]);
    assert_eq!(mutations.len(), 1);

    published.update(control, new_text.clone());
    assert_eq!(published.origins[&control], expected[2]);
    assert!(published.update(control, new_text).is_empty());
}

#[test]
fn replaced_outermost_control_takes_the_new_line() {
    SOURCE_LABELS.set(true);
    let text = render_with_owner(&Page, |_| TextBlock::new().text("a").into());
    let button = render_with_owner(&Page, |_| Button::new().into());
    let expected = origin(&button);

    let shell = render_with_owner(&Shell, |_| Border::new().content(text).into());
    let (mut published, shell) = Published::mount(shell);
    let page = published.only_child(shell);

    published.update(page, button);
    assert_eq!(published.origins[&page], expected);
}

#[test]
fn labels_off_record_nothing_and_add_no_updates() {
    SOURCE_LABELS.set(false);
    let first = render_with_owner(&Page, |_| TextBlock::new().text("a").into());
    let second = render_with_owner(&Page, |_| TextBlock::new().text("a").into());
    let button = render_with_owner(&Page, |_| Button::new().into());

    let shell = render_with_owner(&Shell, |_| Border::new().content(first).into());
    let (mut published, shell) = Published::mount(shell);
    let page = published.only_child(shell);

    assert!(published.update(page, second).is_empty());
    published.update(page, button);
    assert!(
        published
            .origins
            .values()
            .all(|origin| *origin == Origin::default())
    );
}
