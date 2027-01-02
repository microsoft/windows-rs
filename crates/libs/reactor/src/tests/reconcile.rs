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
fn lazy_rows_record_the_component_that_declared_the_list() {
    SOURCE_LABELS.set(true);
    let list = render_with_owner(&Page, |_| {
        let rows = VirtualSource::new(0, 1, |index| index, |_| TextBlock::new());
        ItemsRepeater::new().virtual_source(rows).into()
    });
    let (published, collection) = Published::mount(list);

    let work = published
        .runtime
        .graph
        .virtual_work(RealizationRequest::Realize {
            collection,
            container: RealizedContainer(0),
            index: 0,
            source_revision: 0,
        });
    let Some(VirtualWork::Realize { view, .. }) = work else {
        panic!("no row");
    };
    let label = |view: &View| origin(view).label(ObjectType::TextBlock);
    // This file is part of Reactor, so the labels have no line.
    assert_eq!(
        label(&view).as_deref(),
        Some("v=1|owner=Page|element=TextBlock")
    );
    assert_eq!(label(&TextBlock::new().into()), None);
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
