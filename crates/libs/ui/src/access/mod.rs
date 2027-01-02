//! What elements are to assistive technology, and the snapshot of them that a backend exposes.

// Without the feature, the backend never asks for a snapshot or sends requests.
#![cfg_attr(not(feature = "accessibility"), allow(dead_code))]

use super::*;
use std::collections::HashMap;
use std::sync::Arc;

mod text;
pub(crate) use text::*;

/// The value of a slider or progress bar, for assistive technology.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeValue {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    /// How far the value moves for an arrow key.
    pub small_change: f64,
    /// How far the value moves for Page Up or Page Down.
    pub large_change: f64,
}

/// Whether a check box, toggle switch, or checkable menu item is checked, for assistive
/// technology. Set with [`Framed::toggled`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    Off,
    On,
    /// Neither checked nor unchecked, such as a check box for a set whose items are partly
    /// checked.
    Indeterminate,
}

impl From<bool> for Toggle {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

/// What an element is to assistive technology such as screen readers. Set with
/// [`Framed::role`]. Its state is declared apart from it: [`Framed::toggled`],
/// [`Framed::selected`], [`Framed::range`], [`Framed::expanded`], and [`Framed::value`], and
/// assistive technology is offered the actions each state implies.
///
/// Without a role, an element that responds to clicks is a button, a label is text, a text field
/// is an edit box, a list is a list of items, and other elements are not exposed themselves,
/// only what is inside them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Role {
    Button,
    CheckBox,
    RadioButton,
    /// A button with a primary action and a menu of related choices, such as a
    /// [`split_button`](crate::split_button). It is invoked, or toggled, for the primary action
    /// and expanded for the menu.
    SplitButton,
    /// A toggle switch.
    Switch,
    Slider,
    /// A numeric value stepped up and down, such as a number box: a text field with spin
    /// buttons. Assistive technology sets the value with [`Framed::on_set_value`]. Its
    /// elements stay exposed, so the field it is edited with is its child.
    Spinner,
    /// A progress bar, with no [`range`](Framed::range) while it shows work underway without
    /// how much is done.
    ProgressBar,
    Tab,
    /// A set of tabs.
    TabList,
    List,
    /// An item in a list. The rows of a [`List`](crate::List) have this role, and are selected
    /// as the list declares.
    ListItem,
    Text,
    Edit,
    /// A named group of elements.
    Group,
    /// A message about the state of the application, such as an [`info_bar`](crate::info_bar).
    Status,
    /// A button that opens a list to choose from, exposing the chosen item as its value.
    ComboBox,
    /// A link, such as a clickable span of a label.
    Link,
    /// A picture. An [`image`](crate::image) with a name or tooltip has this role; one without
    /// is decorative and not exposed.
    Image,
    /// A dialog shown over the window, such as a [dialog](crate::dialog), named by its title.
    Dialog,
    /// A region that scrolls what is inside it. A [`scroll_view`](crate::scroll_view) has this
    /// role unless it holds the items of a list, tab list, or combo box, which then contain the
    /// items directly.
    ScrollView,
    /// A row of menus, such as a [`menu_bar`](crate::menu_bar).
    MenuBar,
    /// An open menu of commands.
    Menu,
    /// A command in a menu, checkable if it is [`toggled`](Framed::toggled).
    MenuItem,
    /// A line between groups of elements, such as menu items.
    Separator,
    /// A list whose rows have cells in columns under a header, such as a [`table`](crate::table).
    /// Its rows are exposed as [`TableRow`](Self::TableRow)s, and the cells in them are found by
    /// row and column.
    Table,
    /// The row of column headers of a table.
    Header,
    /// The header of a table column, in the table's [`Header`](Self::Header).
    ColumnHeader,
    /// A row of a table.
    TableRow,
    /// A cell of a table row. Its column is its position among the row's cells.
    Cell,
}

impl Role {
    /// Whether an element with this role is named by the text inside it.
    fn named_by_content(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::CheckBox
                | Self::RadioButton
                | Self::Switch
                | Self::SplitButton
                | Self::Tab
                | Self::ListItem
                | Self::Link
                | Self::MenuItem
                | Self::ColumnHeader
                | Self::TableRow
                | Self::Cell
        )
    }

    /// Whether an element with this role hides the elements inside it.
    fn atomic(self) -> bool {
        !matches!(
            self,
            Self::TabList
                | Self::List
                | Self::ListItem
                | Self::Group
                | Self::Status
                | Self::ComboBox
                | Self::Dialog
                | Self::ScrollView
                | Self::MenuBar
                | Self::Menu
                | Self::Table
                | Self::Header
                | Self::TableRow
                | Self::Cell
                | Self::Spinner
        )
    }
}

/// How urgently assistive technology reads a change to a live element, set with
/// [`Framed::live`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Politeness {
    /// Read when the user is idle, such as a count of search results.
    Polite,
    /// Read at once, interrupting what is being read, such as an error.
    Assertive,
}

/// Accessibility properties beyond the role. Most elements need at most the role.
#[derive(Clone, Default)]
pub(crate) struct Access {
    pub name: Option<String>,
    pub on_set_value: Option<Callback<f64>>,
    pub on_set_width: Option<Callback<f32>>,
    pub expanded: Option<bool>,
    pub toggle: Option<Toggle>,
    pub selected: Option<bool>,
    /// The item's index in its set, from zero, and the set's size.
    pub position: Option<(usize, usize)>,
    pub range: Option<RangeValue>,
    pub value: Option<String>,
    pub live: Option<Politeness>,
}

impl Access {
    /// Combines properties, preferring those set in `over`.
    pub fn merge(under: Option<Box<Self>>, over: Option<Box<Self>>) -> Option<Box<Self>> {
        match (under, over) {
            (Some(under), Some(over)) => Some(Box::new(Self {
                name: over.name.or(under.name),
                on_set_value: over.on_set_value.or(under.on_set_value),
                on_set_width: over.on_set_width.or(under.on_set_width),
                expanded: over.expanded.or(under.expanded),
                toggle: over.toggle.or(under.toggle),
                selected: over.selected.or(under.selected),
                position: over.position.or(under.position),
                range: over.range.or(under.range),
                value: over.value.or(under.value),
                live: over.live.or(under.live),
            })),
            (under, over) => over.or(under),
        }
    }
}

/// A request from assistive technology, delivered to the UI thread as an [`Event::Action`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Clicks an element, as for invoking a button or toggling a check box.
    Click,
    /// Selects a list item, or clicks anything else.
    Select,
    SetValue(f64),
    /// Resizes an element to a width in DIPs, as for a column header.
    SetWidth(f32),
    Focus,
    /// Replaces the text of a text field.
    SetText(String),
    /// Selects a range of a text field's displayed text.
    SelectText(Range<usize>),
    /// Scrolls the views around a text field to show a range of its displayed text.
    RevealText(Range<usize>),
    /// Shows or hides what an element expands, by opening its popup or clicking it.
    Expand(bool),
    /// Scrolls the views and lists around an element to show it.
    Reveal,
    /// Scrolls a list or scroll view along an axis.
    Scroll(Axis, Scroll),
}

impl Action {
    /// Whether the action only changes what is shown, so it applies to disabled elements too.
    pub fn reads(&self) -> bool {
        matches!(self, Self::RevealText(_) | Self::Reveal)
    }
}

/// How far a list or scroll view is scrolled along each axis, for assistive technology.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AccessScroll {
    pub horizontal: AccessAxis,
    pub vertical: AccessAxis,
}

impl AccessScroll {
    pub fn axis(&self, axis: Axis) -> AccessAxis {
        match axis {
            Axis::Horizontal => self.horizontal,
            Axis::Vertical => self.vertical,
        }
    }
}

/// How far a viewport is scrolled along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AccessAxis {
    /// The offset as a percentage of the furthest offset, or `None` if the content fits.
    pub percent: Option<f64>,
    /// The viewport's length as a percentage of the content's.
    pub view: f64,
}

impl AccessAxis {
    fn new(offset: f64, viewport: f32, content: f64) -> Self {
        let max = content - viewport as f64;
        Self {
            percent: (max > 0.0).then(|| (offset / max * 100.0).clamp(0.0, 100.0)),
            view: if content > 0.0 {
                (viewport as f64 / content * 100.0).min(100.0)
            } else {
                100.0
            },
        }
    }
}

/// An exposed element in an [`AccessTree`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AccessNode {
    pub id: NodeId,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// A list's named group, present while any of its entries are built.
    pub list_group: bool,
    /// `None` for the window.
    pub role: Option<Role>,
    pub name: String,
    pub help: String,
    /// The access key, a letter or digit, which assistive technology reports with Alt.
    pub access_key: Option<char>,
    pub automation_id: Option<&'static str>,
    /// The element's bounds in window coordinates, even where they are scrolled out of view.
    pub bounds: Rect,
    /// The part of the bounds that can be seen.
    pub visible: Rect,
    /// Open popups count their nesting, so hit testing finds the topmost.
    pub layer: u32,
    pub enabled: bool,
    pub focusable: bool,
    pub settable: bool,
    /// Whether assistive technology can set the element's width.
    pub resizable: bool,
    /// The content of a text field.
    pub text: Option<Box<AccessText>>,
    /// Whether what the element shows or hides is shown, for elements that expand.
    pub expanded: Option<bool>,
    /// Whether the element is checked, for elements that toggle.
    pub toggle: Option<Toggle>,
    /// Whether the element is selected, for items of a set.
    pub selected: Option<bool>,
    /// The element's value in a range, for sliders, spinners, and progress bars that show how
    /// much is done.
    pub range: Option<RangeValue>,
    /// The chosen item of a combo box.
    pub value: Option<String>,
    /// How far a list or scroll view is scrolled.
    pub scroll: Option<AccessScroll>,
    /// An item's position in its set, from one, and the set's size: a list row's among the rows,
    /// or as declared.
    pub position: Option<(usize, usize)>,
    /// A list row that opens when invoked, or a column header that responds to clicks.
    pub invokable: bool,
    /// A table's row and column counts.
    pub grid: Option<(usize, usize)>,
    /// The selected row's key, kept from the last published snapshot while the row is out of view.
    selected_key: Option<ElementKey>,
    /// A table cell's row and column, from zero.
    pub cell: Option<(usize, usize)>,
    /// A tree row's level, from one for a top-level item.
    pub level: Option<usize>,
    pub live: Option<Politeness>,
}

impl AccessNode {
    /// An enabled element with nothing else set.
    fn new(
        id: NodeId,
        parent: Option<usize>,
        role: Option<Role>,
        bounds: Rect,
        visible: Rect,
        layer: u32,
    ) -> Self {
        Self {
            id,
            parent,
            children: Vec::new(),
            list_group: false,
            role,
            name: String::new(),
            help: String::new(),
            access_key: None,
            automation_id: None,
            bounds,
            visible,
            layer,
            enabled: true,
            focusable: false,
            settable: false,
            resizable: false,
            text: None,
            expanded: None,
            toggle: None,
            selected: None,
            range: None,
            value: None,
            scroll: None,
            position: None,
            invokable: false,
            grid: None,
            selected_key: None,
            cell: None,
            level: None,
            live: None,
        }
    }

    pub fn offscreen(&self) -> bool {
        self.visible.width() <= 0.0 || self.visible.height() <= 0.0
    }
}

/// A change between two snapshots, which a backend reports to assistive technology.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AccessEvent {
    Focus(NodeId),
    Name(NodeId),
    /// The element's toggle state changed.
    Toggle(NodeId),
    /// Whether the element is selected changed.
    Selected(NodeId),
    /// The element's value in its range changed.
    Range(NodeId),
    Enabled(NodeId),
    /// The element's children were added, removed, or reordered.
    Children(NodeId),
    /// A text field's text changed.
    Text(NodeId),
    /// A text field's selection or caret moved.
    TextSelection(NodeId),
    /// An element expanded or collapsed.
    Expanded(NodeId),
    /// The value of an element other than a text field changed.
    Value(NodeId),
    /// A list or scroll view scrolled along an axis.
    Scroll(NodeId, Axis),
    /// The part of a list's or scroll view's content in view changed size, or whether it can
    /// scroll, along an axis.
    ScrollSize(NodeId, Axis),
    /// A live element appeared, became live, or its name changed.
    Live(NodeId),
}

/// What a node's place in the tree says about it.
#[derive(Clone, Copy)]
enum Hint {
    None,
    /// A list row: whether it is selected, its index, the number of rows, whether the list
    /// opens rows, and where it sits if the list is a tree.
    Row {
        selected: bool,
        index: usize,
        count: usize,
        invokable: bool,
        tree: Option<TreeItem>,
    },
    /// Inside a popup's anchor, and whether the popup is open. Applies to the outermost exposed
    /// elements.
    Anchor(bool),
}

/// The exposed elements of a window as of a submitted frame. Element 0 is the window.
#[derive(Debug, Default)]
pub(crate) struct AccessTree {
    pub nodes: Vec<AccessNode>,
    /// The focused element, while the window has focus.
    pub focus: Option<NodeId>,
    /// The focused list, when `focus` is reported on its selected row instead.
    focus_list: Option<NodeId>,
    index: HashMap<NodeId, usize>,
}

impl AccessTree {
    /// The identity of the window element.
    pub const WINDOW: NodeId = NodeId(0);

    pub fn build(
        root: &Node,
        window: Rect,
        focused: Option<(NodeId, usize)>,
        old: Option<&Self>,
    ) -> Self {
        let count = old.map_or(0, |tree| tree.nodes.len());
        let mut tree = Self {
            nodes: Vec::with_capacity(count),
            index: HashMap::with_capacity(count),
            ..Self::default()
        };
        tree.push(AccessNode::new(Self::WINDOW, None, None, window, window, 0));
        tree.walk(root, 0, window, old, 0, Hint::None);
        // A focused element inside an atomic one is reported as the atomic one, and a focused
        // label as its focused link.
        tree.focus = focused.and_then(|(mut id, link)| {
            if tree.index.contains_key(&link_id(id, link)) {
                return Some(link_id(id, link));
            }
            for ancestor in root.path(id)?.into_iter().rev().skip(1) {
                if tree.index.contains_key(&id) {
                    break;
                }
                id = ancestor.id;
            }
            tree.index.contains_key(&id).then_some(id)
        });
        // A focused list reports focus on its selected row, which the arrow keys move, as
        // WinUI's ListView does.
        if let Some(row) = tree
            .focus
            .and_then(|id| tree.selection(tree.get(id)?).next())
        {
            tree.focus_list = tree.focus;
            tree.focus = Some(row);
        }
        tree
    }

    fn push(&mut self, node: AccessNode) -> usize {
        let index = self.nodes.len();
        self.index.insert(node.id, index);
        if let Some(parent) = node.parent {
            self.nodes[parent].children.push(index);
        }
        self.nodes.push(node);
        index
    }

    /// Adds the exposed elements of `node` under `parent`.
    fn walk(
        &mut self,
        node: &Node,
        parent: usize,
        clip: Rect,
        old: Option<&Self>,
        layer: u32,
        hint: Hint,
    ) {
        let window = self.nodes[0].bounds;
        let clip = node.clip.map_or(clip, |slot| intersect(slot, clip));
        let visible = intersect(node.bounds, clip);
        let role = self.exposed_role(node, parent, hint);
        let outer = parent;
        let parent = match role {
            Some(role) => {
                let index = self.expose(node, parent, role, hint, visible, layer);
                // A cell of text is read by its name, as a button is, rather than also exposing
                // the labels that name it.
                if role.atomic() || role == Role::Cell && only_text(node) {
                    // An element read as a whole that opens a popup, as a split button opens its
                    // menu, is expanded while the popup is open, and the popup's content is
                    // placed beside it, as an anchor's is.
                    if let Some(popup) = node.held_popup()
                        && let NodeKind::Popup(state) = &popup.kind
                    {
                        let expanded = &mut self.nodes[index].expanded;
                        *expanded = expanded.or(Some(state.open));
                        for content in &popup.children[1..] {
                            self.walk(content, outer, window, old, layer + 1, Hint::None);
                        }
                    }
                    return;
                }
                index
            }
            None => parent,
        };
        // An anchor's state passes through elements that are not exposed.
        let inherited = match (role, hint) {
            (None, Hint::Anchor(open)) => Hint::Anchor(open),
            _ => Hint::None,
        };
        match &node.kind {
            NodeKind::List(list) => {
                let (header, rows) = list.split(&node.children);
                let first = self.nodes.len();
                if let Some(header) = header {
                    let band = list.header_band(visible);
                    self.walk(header, parent, band, old, layer, inherited);
                }
                if self.nodes[parent].role == Some(Role::Table) {
                    let columns = self.nodes[first..]
                        .iter()
                        .filter(|node| node.role == Some(Role::ColumnHeader))
                        .count();
                    self.nodes[parent].grid = Some((list.count, columns));
                }
                let visible = intersect(list.scroll.viewport, visible);
                for (entry, child) in list.entries().zip(rows) {
                    let container = list.group(entry.index).map_or(parent, |group| {
                        self.list_group(parent, group, child.bounds, visible)
                    });
                    if entry.part == ListPart::Header {
                        self.walk(child, container, visible, old, layer, inherited);
                        continue;
                    }
                    let index = entry.index;
                    let selected = list.selected == Some(index);
                    if selected {
                        self.nodes[parent].selected_key = child.key;
                    }
                    let hint = Hint::Row {
                        selected,
                        index,
                        count: list.count,
                        invokable: list.on_invoke.is_some(),
                        tree: list.tree_item(index),
                    };
                    self.walk(child, container, visible, old, layer, hint);
                }
                if list.selected.is_some() && self.nodes[parent].selected_key.is_none() {
                    self.nodes[parent].selected_key =
                        old.and_then(|tree| tree.get(node.id)?.selected_key);
                }
            }
            NodeKind::Scroll(view) => {
                let visible = intersect(view.scroll.viewport, visible);
                for child in &node.children {
                    self.walk(child, parent, visible, old, layer, inherited);
                }
            }
            // Popup content is placed over the window, outside any scroll view around the popup.
            // A combo box is its anchor, so only its content is inside it.
            NodeKind::Popup(state) => {
                let (anchor, content) = node.children.split_first().unwrap();
                if role != Some(Role::ComboBox) {
                    // A context popup's anchor is not a button that opens it.
                    let hint = if state.context {
                        inherited
                    } else {
                        Hint::Anchor(state.open)
                    };
                    self.walk(anchor, parent, clip, old, layer, hint);
                }
                for content in content {
                    self.walk(content, parent, window, old, layer + 1, Hint::None);
                }
            }
            _ => {
                for child in &node.children {
                    self.walk(child, parent, clip, old, layer, inherited);
                }
            }
        }
    }

    /// The group spans its built entries, which need not include the heading.
    fn list_group(&mut self, parent: usize, group: &ListGroup, bounds: Rect, clip: Rect) -> usize {
        if let Some(&index) = self.index.get(&group.id) {
            let node = &mut self.nodes[index];
            node.bounds = union(node.bounds, bounds);
            node.visible = intersect(node.bounds, clip);
            return index;
        }
        let list = &self.nodes[parent];
        let mut node = AccessNode::new(
            group.id,
            Some(parent),
            Some(Role::Group),
            bounds,
            intersect(bounds, clip),
            list.layer,
        );
        node.enabled = list.enabled;
        node.list_group = true;
        node.name.clone_from(&group.title);
        self.push(node)
    }

    /// The role `node` is exposed with under `parent`, if any. Items are children of their
    /// container, as in WinUI, so a scroll view holding them is part of the container, and the
    /// rows of a table are table rows.
    fn exposed_role(&self, node: &Node, parent: usize, hint: Hint) -> Option<Role> {
        let parent_role = self.item_container(parent).role;
        match role(node, hint) {
            Some(Role::ScrollView)
                if matches!(node.kind, NodeKind::Scroll(_))
                    && matches!(
                        parent_role,
                        Some(Role::List | Role::TabList | Role::ComboBox | Role::Menu)
                    ) =>
            {
                None
            }
            Some(Role::ListItem) if parent_role == Some(Role::Table) => Some(Role::TableRow),
            role => role,
        }
    }

    /// Adds `node` under `parent` as an element with `role`, with its links, and returns its
    /// index.
    fn expose(
        &mut self,
        node: &Node,
        parent: usize,
        role: Role,
        hint: Hint,
        visible: Rect,
        layer: u32,
    ) -> usize {
        // A cell's column is its position among the cells of its row.
        let cell = match (role, self.nodes[parent].role) {
            (Role::Cell, Some(Role::TableRow)) => {
                let row = &self.nodes[parent];
                let column = row
                    .children
                    .iter()
                    .filter(|&&index| self.nodes[index].role == Some(Role::Cell))
                    .count();
                row.position.map(|(position, _)| (position - 1, column))
            }
            _ => None,
        };
        let combo = match (&node.kind, role) {
            (NodeKind::Popup(state), Role::ComboBox) => Some(state.open),
            _ => None,
        };
        let access = node.access.as_ref();
        let (name, help) = name_and_help(node, role);
        let tree = match hint {
            Hint::Row { tree, .. } => tree,
            _ => None,
        };
        let element = AccessNode::new(
            node.id,
            Some(parent),
            Some(role),
            node.bounds,
            visible,
            layer,
        );
        let index = self.push(AccessNode {
            name,
            help,
            access_key: node.access_key,
            automation_id: node.tag,
            enabled: node.enabled,
            focusable: focus_target(node).is_focusable()
                || matches!(hint, Hint::Row { .. }) && node.enabled,
            settable: access.is_some_and(|access| access.on_set_value.is_some()),
            resizable: access.is_some_and(|access| access.on_set_width.is_some()),
            text: match &node.kind {
                NodeKind::TextField(field) => Some(Box::new(AccessText::new(
                    field,
                    node.bounds,
                    visible,
                    node.enabled,
                ))),
                _ => None,
            },
            expanded: access
                .and_then(|access| access.expanded)
                .or(combo)
                .or(match hint {
                    Hint::Anchor(open) => Some(open),
                    _ => tree.and_then(|item| item.expanded),
                }),
            toggle: access.and_then(|access| access.toggle),
            selected: match hint {
                Hint::Row { selected, .. } => Some(selected),
                _ => access.and_then(|access| access.selected),
            },
            range: access.and_then(|access| access.range),
            value: access.and_then(|access| access.value.clone()),
            live: access.and_then(|access| access.live),
            scroll: scroll(node),
            position: match hint {
                Hint::Row { index, count, .. } => Some((index + 1, count)),
                _ => access
                    .and_then(|access| access.position)
                    .map(|(index, count)| (index + 1, count)),
            },
            invokable: matches!(
                hint,
                Hint::Row {
                    invokable: true,
                    ..
                }
            ) || role == Role::ColumnHeader && node.is_pressable(),
            cell,
            level: tree.map(|item| item.depth + 1),
            ..element
        });
        if let NodeKind::Label { text, links, .. } = &node.kind
            && let Some(line) = text.built()
        {
            // Focus goes to the links rather than the label, unless it is a row.
            if !matches!(hint, Hint::Row { .. }) {
                self.nodes[index].focusable = false;
            }
            let origin = Text::origin(node.bounds, line);
            for (link, range) in links.iter().map(|link| &link.range).enumerate() {
                let bounds = line
                    .range_bounds(range.clone())
                    .into_iter()
                    .map(|rect| rect.offset(origin.x, origin.y))
                    .reduce(union)
                    .unwrap_or(Rect::from_xywh(origin.x, origin.y, 0.0, 0.0));
                let id = link_id(node.id, link);
                let visible = intersect(bounds, visible);
                let element =
                    AccessNode::new(id, Some(index), Some(Role::Link), bounds, visible, layer);
                self.push(AccessNode {
                    name: text.string[range.clone()].to_string(),
                    enabled: node.enabled,
                    focusable: node.enabled,
                    ..element
                });
            }
        }
        index
    }

    pub fn get(&self, id: NodeId) -> Option<&AccessNode> {
        self.index.get(&id).map(|&index| &self.nodes[index])
    }

    /// The parent, first child, last child, previous sibling, or next sibling of an element.
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        Some(self.nodes[self.get(id)?.parent?].id)
    }

    /// A list group owns the row in the navigation tree, not in the selection or grid.
    fn item_container(&self, parent: usize) -> &AccessNode {
        let node = &self.nodes[parent];
        if node.list_group {
            return &self.nodes[node.parent.unwrap()];
        }
        node
    }

    pub fn selection_container(&self, node: &AccessNode) -> Option<NodeId> {
        Some(self.item_container(node.parent?).id)
    }

    fn items<'a>(&'a self, node: &'a AccessNode) -> impl Iterator<Item = &'a AccessNode> {
        node.children
            .iter()
            .flat_map(|index| {
                let child = &self.nodes[*index];
                if child.list_group {
                    &child.children[..]
                } else {
                    std::slice::from_ref(index)
                }
            })
            .map(|&index| &self.nodes[index])
    }

    pub fn selection<'a>(&'a self, node: &'a AccessNode) -> impl Iterator<Item = NodeId> + 'a {
        self.items(node)
            .filter(|item| item.selected == Some(true))
            .map(|item| item.id)
    }

    pub fn child(&self, id: NodeId, last: bool) -> Option<NodeId> {
        let children = &self.get(id)?.children;
        let index = if last {
            children.last()
        } else {
            children.first()
        };
        Some(self.nodes[*index?].id)
    }

    pub fn sibling(&self, id: NodeId, next: bool) -> Option<NodeId> {
        let node = self.get(id)?;
        let siblings = &self.nodes[node.parent?].children;
        let position = siblings
            .iter()
            .position(|&index| self.nodes[index].id == id)?;
        let index = if next {
            siblings.get(position + 1)
        } else {
            position
                .checked_sub(1)
                .and_then(|position| siblings.get(position))
        };
        Some(self.nodes[*index?].id)
    }

    /// The table an element is in.
    pub fn table_of(&self, id: NodeId) -> Option<NodeId> {
        let mut index = self.get(id)?.parent;
        while let Some(current) = index {
            let node = &self.nodes[current];
            if node.role == Some(Role::Table) {
                return Some(node.id);
            }
            index = node.parent;
        }
        None
    }

    /// A table's column headers, in column order.
    pub fn column_headers(&self, table: NodeId) -> Vec<NodeId> {
        let mut headers = Vec::new();
        let Some(&start) = self.index.get(&table) else {
            return headers;
        };
        let mut stack: Vec<usize> = self.nodes[start].children.iter().rev().copied().collect();
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            match node.role {
                Some(Role::ColumnHeader) => headers.push(node.id),
                Some(Role::TableRow) => {}
                _ => stack.extend(node.children.iter().rev()),
            }
        }
        headers
    }

    /// The cell of a table at a row and column, if its row is built.
    pub fn table_cell(&self, table: NodeId, row: usize, column: usize) -> Option<NodeId> {
        let table = self.get(table)?;
        self.items(table)
            .filter(|node| node.role == Some(Role::TableRow))
            .flat_map(|node| &node.children)
            .map(|&index| &self.nodes[index])
            .find(|node| node.cell == Some((row, column)))
            .map(|node| node.id)
    }

    /// The innermost element at a point, in the topmost layer.
    pub fn hit(&self, point: Vector2) -> Option<NodeId> {
        let contains = |rect: &Rect| {
            point.x >= rect.left
                && point.x < rect.right
                && point.y >= rect.top
                && point.y < rect.bottom
        };
        // Later elements are drawn over earlier ones, and children follow their parents.
        let mut best: Option<&AccessNode> = None;
        for node in self.nodes.iter().skip(1).rev() {
            if contains(&node.visible) && best.is_none_or(|best| node.layer > best.layer) {
                best = Some(node);
            }
        }
        best.map(|node| node.id)
    }

    /// The element holding keyboard focus and, for a list, its selected key. Focus on a list moves
    /// between the list and its selected row as scrolling builds and drops the row, which is not a
    /// focus change.
    fn focus_owner(&self) -> Option<(NodeId, Option<ElementKey>)> {
        let owner = self.get(self.focus_list.or(self.focus)?)?;
        Some((owner.id, owner.selected_key))
    }

    /// What changed since `old`.
    pub fn changes(&self, old: &Self) -> Vec<AccessEvent> {
        let mut events = Vec::new();
        // Focus comes first, so a change that moves focus and selection together, such as an
        // arrow key in a radio group, is not read as a change to the element losing focus.
        if let Some(focus) = self.focus.filter(|focus| old.focus != Some(*focus))
            && self.focus_owner() != old.focus_owner()
        {
            events.push(AccessEvent::Focus(focus));
        }
        for node in &self.nodes {
            let Some(before) = old.get(node.id) else {
                if node.live.is_some() {
                    events.push(AccessEvent::Live(node.id));
                }
                // A row built already selected, as when End selects a row out of view, was
                // selected in this frame only if its list's selected row was another. Scrolling
                // back to a selected row, or moving it by changing rows above it, builds it again
                // without selecting it.
                if node.selected == Some(true)
                    && matches!(node.role, Some(Role::ListItem | Role::TableRow))
                    && let Some(list) = node.parent.map(|parent| self.item_container(parent))
                    && old
                        .get(list.id)
                        .is_some_and(|before| before.selected_key != list.selected_key)
                {
                    events.push(AccessEvent::Selected(node.id));
                }
                continue;
            };
            let children = node.children.iter().map(|&i| self.nodes[i].id);
            let previous = before.children.iter().map(|&i| old.nodes[i].id);
            if children.ne(previous) {
                events.push(AccessEvent::Children(node.id));
            }
            if node.name != before.name {
                events.push(AccessEvent::Name(node.id));
            }
            if node.live.is_some() && (node.name != before.name || before.live.is_none()) {
                events.push(AccessEvent::Live(node.id));
            }
            if node.toggle != before.toggle {
                events.push(AccessEvent::Toggle(node.id));
            }
            if node.selected != before.selected {
                events.push(AccessEvent::Selected(node.id));
            }
            if node.range != before.range {
                events.push(AccessEvent::Range(node.id));
            }
            if node.enabled != before.enabled {
                events.push(AccessEvent::Enabled(node.id));
            }
            if node.expanded != before.expanded {
                events.push(AccessEvent::Expanded(node.id));
            }
            if node.value != before.value {
                events.push(AccessEvent::Value(node.id));
            }
            if let (Some(scroll), Some(old)) = (node.scroll, before.scroll) {
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let (scroll, old) = (scroll.axis(axis), old.axis(axis));
                    if scroll.percent != old.percent {
                        events.push(AccessEvent::Scroll(node.id, axis));
                    }
                    if scroll.view != old.view || scroll.percent.is_some() != old.percent.is_some()
                    {
                        events.push(AccessEvent::ScrollSize(node.id, axis));
                    }
                }
            }
            if let (Some(text), Some(old)) = (&node.text, &before.text) {
                if !text.text.ptr_eq(&old.text) && text.text != old.text {
                    events.push(AccessEvent::Text(node.id));
                }
                if text.selection != old.selection {
                    events.push(AccessEvent::TextSelection(node.id));
                }
            }
        }
        events
    }
}

/// The identity of the link at `index` in a label. Node ids are allocated from one, so they
/// never reach the high bits that hold the link. A label has at most 65,535 links.
pub(crate) fn link_id(label: NodeId, index: usize) -> NodeId {
    assert!(index < 0xffff, "a label has more than 65,535 links");
    NodeId(label.0 | (index as u64 + 1) << 48)
}

/// The label and link index of an id from [`link_id`], or `None` for a node id.
pub(crate) fn split_link(id: NodeId) -> Option<(NodeId, usize)> {
    let link = id.0 >> 48;
    (link != 0).then(|| (NodeId(id.0 & ((1 << 48) - 1)), link as usize - 1))
}

fn union(a: Rect, b: Rect) -> Rect {
    Rect::new(
        a.left.min(b.left),
        a.top.min(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
    )
}

/// The role a node is exposed with, or `None` if only what is inside it is exposed.
fn role(node: &Node, hint: Hint) -> Option<Role> {
    if let Some(role) = node.role {
        return Some(role);
    }
    if let Hint::Row { .. } = hint {
        return Some(Role::ListItem);
    }
    let access = node.access.as_deref();
    match &node.kind {
        _ if node.is_interactive() && node.takes_focus() => Some(Role::Button),
        NodeKind::Label { text, .. } if !is_icon(text) && !text.string.is_empty() => {
            Some(Role::Text)
        }
        NodeKind::TextField(_) => Some(Role::Edit),
        NodeKind::List(_) => Some(Role::List),
        NodeKind::Scroll(_) => Some(Role::ScrollView),
        NodeKind::Image { .. } | NodeKind::Drawing(_)
            if access.is_some_and(|access| access.name.is_some()) || node.tooltip.is_some() =>
        {
            Some(Role::Image)
        }
        _ if access.is_some_and(|access| access.name.is_some()) => Some(Role::Group),
        _ => None,
    }
}

/// Whether nothing inside a node would be exposed but labels without links.
fn only_text(node: &Node) -> bool {
    node.children.iter().all(|child| {
        let text = match role(child, Hint::None) {
            None => true,
            Some(Role::Text) => {
                matches!(&child.kind, NodeKind::Label { links, .. } if links.is_empty())
            }
            Some(_) => false,
        };
        text && only_text(child)
    })
}

/// Glyphs from the icon font have no text for a screen reader to read.
fn is_icon(text: &Text) -> bool {
    text.family.as_deref() == Some(theme::ICON_FONT_FAMILY)
}

/// The node that takes focus for an element: a popup's anchor for the popup.
pub(crate) fn focus_target(node: &Node) -> &Node {
    match &node.kind {
        NodeKind::Popup(_) => &node.children[0],
        _ => node,
    }
}

/// The name and help text of an element: its declared name, else its content for roles named
/// by content, else a label's text or a field's placeholder. A tooltip supplies a missing name
/// or, if it differs from the name, help text.
fn name_and_help(node: &Node, role: Role) -> (String, String) {
    let name = node
        .access
        .as_ref()
        .and_then(|access| access.name.clone())
        .or_else(|| role.named_by_content().then(|| content_name(node)))
        .or_else(|| match &node.kind {
            NodeKind::Label { text, .. } => Some(text.string.clone()),
            NodeKind::TextField(field) => Some(field.placeholder.string.clone()),
            _ => None,
        })
        .filter(|name| !name.is_empty());
    match (name, node.tooltip.clone()) {
        (Some(name), tip) => {
            let help = tip.filter(|tip| *tip != name).unwrap_or_default();
            (name, help)
        }
        (None, tip) => (tip.unwrap_or_default(), String::new()),
    }
}

/// How far a list or scroll view is scrolled.
fn scroll(node: &Node) -> Option<AccessScroll> {
    let (scroll, extent) = node.scroll()?;
    Some(AccessScroll {
        horizontal: AccessAxis::new(
            scroll.offset_x,
            scroll.viewport.width(),
            scroll.extent_x as f64,
        ),
        vertical: AccessAxis::new(scroll.offset, scroll.viewport.height(), extent),
    })
}

fn content_name(node: &Node) -> String {
    let mut name = String::new();
    node.visit(&mut |node| {
        if let NodeKind::Label { text, .. } = &node.kind
            && !is_icon(text)
            && !text.string.is_empty()
        {
            if !name.is_empty() {
                name.push(' ');
            }
            name.push_str(&text.string);
        }
    });
    name
}

/// The list containing a row, and the row's index.
pub(crate) fn list_row(root: &Node, id: NodeId) -> Option<(NodeId, usize)> {
    let path = root.path(id)?;
    let parent = *path.get(path.len().checked_sub(2)?)?;
    let NodeKind::List(list) = &parent.kind else {
        return None;
    };
    let (index, _) = list
        .rows(&parent.children)
        .find(|(_, child)| child.id == id)?;
    Some((parent.id, index))
}
