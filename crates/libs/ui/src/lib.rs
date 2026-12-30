#![doc = include_str!("../readme.md")]
// Without a backend nothing drives the core, and its text types are uninhabited.
#![cfg_attr(not(windows), allow(dead_code, unused_variables, unreachable_code))]

mod access;
mod application;
mod backend;
mod component;
mod controls;
mod document;
mod driver;
mod element;
mod field;
mod file;
mod image;
mod input;
mod layout;
mod paint;
mod panel;
mod rope;
mod scene;
mod session;
mod style;
mod task;
#[cfg(all(feature = "testing", windows))]
pub mod testing;
#[cfg(all(test, windows))]
mod tests;
mod theme;
mod tree;
mod ui;

use access::*;
use backend::*;
use component::*;
use document::*;
#[cfg(windows)]
use driver::{Drawn, Driver, Next, Platform, Shell, WindowSpec};
use element::*;
use field::*;
use file::*;
use image::*;
use input::*;
use layout::intersect;
use panel::*;
use scene::{Damage, Scene};
use session::*;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::ops::Range;
use std::rc::Rc;
use std::task::Waker;
use std::time::{Duration, Instant};
use style::*;
use task::*;
use tree::*;
use ui::*;

pub use access::{Politeness, RangeValue, Role, Toggle};
pub use application::{Application, Placement};
#[cfg(windows)]
pub use backend::windows::canvas;
pub use component::{Callback, Component, Context, ViewContext};
pub use controls::{
    Button, CheckBox, ColumnWidth, ComboBox, Dialog, DialogButton, Expander, Grid, InfoBar,
    MenuBar, MenuItem, ProgressBar, RadioButton, Severity, Slider, SortOrder, SplitButton, Table,
    TableColumn, TableColumns, Tabs, ToggleSplitButton, ToggleSwitch, accent, button, check_box,
    combo_box, context_menu, dialog, expander, grid, icon_button, info_bar, key_tip, menu,
    menu_bar, menu_item, menu_separator, progress_bar, radio_button, raised, slider, split_button,
    subtle, surface, table, table_column, tabs, text_area, text_control, text_field,
    toggle_split_button, toggle_switch, tooltip, wrap_panel,
};
pub use element::{
    Align, Builder, Drawing, Element, Frame, Framed, Image, Key, Label, Length, List, Modal, Popup,
    Roving, ScrollView, Span, Stack, TextField, TextRun, TreeItem, Window, column, drawing, icon,
    image, label, modal, popup, popup_with, row, scroll_view, span, text_input, window, windows,
};
pub use file::{FileChoice, FileDialog};
pub use image::{ImageSource, Stretch};
pub use input::{
    Cursor, Drag, DragPhase, Hover, HoverPhase, KeyPress, KeyTipPlacement, PointerMove, Routed,
    Shortcut, VirtualKey, Wheel, WheelAmount,
};
pub use layout::Rounding;
pub use paint::{Draw, Viewport};
pub use panel::{Arrange, Layout, Measure, Panel, panel};
pub use rope::Rope;
pub use session::{FocusHandle, FocusTarget, TextSelection, TextSession, TextTarget};
pub use style::{Color, Contrast, Rgba, Style};
pub use task::{Background, Task, Timer, background};
pub use theme::{Appearance, Metric, Metrics, Palette, Theme};
pub use windows_core::Result;
pub use windows_numerics::{Rect, Vector2};
