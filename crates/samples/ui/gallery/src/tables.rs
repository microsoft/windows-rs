use super::*;
use std::rc::Rc;

// Name, size in KB, and parent folder. An item's index here is its key, not its row number.
const ITEMS: &[(&str, u32, Option<usize>)] = &[
    ("Documents", 120, None),
    ("Pictures", 960, None),
    ("Notes.txt", 8, Some(0)),
    ("Report.pdf", 112, Some(0)),
    ("Beach.jpg", 320, Some(1)),
    ("Forest.jpg", 640, Some(1)),
];

pub struct Tables {
    tree: bool,
    widths: [ColumnWidth; 2],
    sort: usize,
    order: SortOrder,
    expanded: [bool; ITEMS.len()],
    selected: Option<usize>,
}

impl Default for Tables {
    fn default() -> Self {
        Self {
            tree: false,
            widths: [ColumnWidth::Fixed(200.0), ColumnWidth::Fill(1.0)],
            sort: 0,
            order: SortOrder::Ascending,
            expanded: [true; ITEMS.len()],
            selected: None,
        }
    }
}

#[derive(Clone)]
pub enum TablesMessage {
    Sort(usize),
    Resize(usize, ColumnWidth),
    Expand(usize, bool),
    Select(usize),
}

impl Tables {
    pub fn tree() -> Self {
        Self {
            tree: true,
            ..Self::default()
        }
    }

    // Sort siblings together, then place each open folder's files immediately below it.
    fn rows(&self) -> Rc<[usize]> {
        let mut ids: Vec<_> = (0..ITEMS.len()).collect();
        ids.sort_by(|&a, &b| match self.sort {
            0 => ITEMS[a].0.cmp(ITEMS[b].0),
            _ => ITEMS[a].1.cmp(&ITEMS[b].1),
        });
        if self.order == SortOrder::Descending {
            ids.reverse();
        }
        if !self.tree {
            ids.retain(|&id| ITEMS[id].2.is_some());
            return ids.into();
        }
        let mut rows = Vec::new();
        for folder in ids.iter().copied().filter(|&id| ITEMS[id].2.is_none()) {
            rows.push(folder);
            if self.expanded[folder] {
                rows.extend(ids.iter().copied().filter(|&i| ITEMS[i].2 == Some(folder)));
            }
        }
        rows.into()
    }
}

impl Component for Tables {
    type Message = TablesMessage;

    fn update(&mut self, message: TablesMessage, _: &mut Context<Self>) {
        match message {
            TablesMessage::Sort(column) => {
                self.order = match column {
                    i if i == self.sort && self.order == SortOrder::Ascending => {
                        SortOrder::Descending
                    }
                    1 if self.sort != 1 => SortOrder::Descending,
                    _ => SortOrder::Ascending,
                };
                self.sort = column;
            }
            TablesMessage::Resize(column, width) => self.widths[column] = width,
            TablesMessage::Expand(id, open) => self.expanded[id] = open,
            TablesMessage::Select(id) => self.selected = Some(id),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let columns = TableColumns::new([
            table_column("Name", self.widths[0]),
            table_column("Size", self.widths[1]).align(Align::End),
        ]);
        let rows = self.rows();
        let selected = rows.iter().position(|&id| Some(id) == self.selected);
        let cells = columns.clone();
        let content = Rc::clone(&rows);
        let select = Rc::clone(&rows);
        let hierarchical = self.tree;
        let list = cx
            .list(rows.len(), Metric::ControlHeight, move |_, index, cx| {
                let id = content[index];
                let (name, size, _) = ITEMS[id];
                let values = [
                    label(name).ellipsis(),
                    label(format!("{size} KB")).ellipsis(),
                ];
                let row = if hierarchical {
                    cells.tree_row(cx, values)
                } else {
                    cells.row(values)
                };
                row.key(id).into()
            })
            .name("Files")
            .selected(selected)
            .on_select(cx.callback(move |i: usize| TablesMessage::Select(select[i])));
        let list = if self.tree {
            let tree = Rc::clone(&rows);
            let expanded = self.expanded;
            list.tree(move |index| {
                let id = tree[index];
                let parent = ITEMS[id].2;
                TreeItem {
                    depth: usize::from(parent.is_some()),
                    expanded: parent.is_none().then_some(expanded[id]),
                }
            })
            .on_expand(
                cx.callback(move |(i, open): (usize, bool)| TablesMessage::Expand(rows[i], open)),
            )
        } else {
            list
        };

        fill_card(if self.tree { "Tree table" } else { "Files" })
            .child(
                table(&columns, list)
                    .height(Length::Fill(1.0))
                    .min_height(160.0)
                    .sorted(self.sort, self.order)
                    .on_sort(cx.callback(TablesMessage::Sort))
                    .on_resize(cx.callback(|(column, width)| TablesMessage::Resize(column, width))),
            )
            .into()
    }
}
