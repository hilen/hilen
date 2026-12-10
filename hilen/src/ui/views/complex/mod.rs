mod alert;
mod alert_err;
mod charts;
mod code_editor;
mod dialog_style;
#[cfg(feature = "diff-view")]
mod diff_view;
mod dpad_view;
mod drawer_shell;
mod drawing_view;
mod file_browser;
#[cfg(feature = "plot")]
mod formula_plot;
mod image_crop;
mod image_viewer;
mod log_view;
mod markdown;
#[cfg(feature = "math")]
pub(crate) mod math;
mod number_view;
mod plot_view;
mod point_view;
mod question;
/// The grip hints at the resize of the window of the system, a build with
/// no `gpu` has none.
#[cfg(feature = "gpu")]
mod resize_grip;
mod tab_row;
mod tab_shell;
/// The buttons act on the window of the system, a build with no `gpu` has none.
#[cfg(feature = "gpu")]
mod window_buttons;

pub use alert::*;
pub use alert_err::*;
pub use charts::*;
pub use code_editor::{
    BracketPair, BracketRules, CodeEditor, CodeEditorStyle, CodePos, CodePress, CodeScope, CommentRules,
    Completion, FindError, FindOptions, GutterIcon, Inlay, MarkKind,
};
pub use dialog_style::DialogStyle;
#[cfg(feature = "diff-view")]
pub use diff_view::{DiffHost, DiffPanel, DiffShown, diff_colors};
pub use dpad_view::DPadView;
pub use drawer_shell::{DRAWER_BAR_HEIGHT, DrawerBar, DrawerColors, DrawerLayer, DrawerShell};
pub use drawing_view::{DrawingView, PathData};
pub use file_browser::{
    FileBrowser, FileBrowserControl, FileBrowserMode, FilePick, FilePicker, FileSort, SortKey,
};
#[cfg(feature = "plot")]
pub use formula_plot::{Graph, GraphView, formula, graphs};
pub use image_crop::{CropShape, ImageCropPrompt, ImageCropRequest, ImageCropView};
pub use image_viewer::{ImageViewer, ImageViewerPage, ImageViewerRequest};
pub use log_view::{LogData, LogLine, LogStyle, LogView};
pub(crate) use markdown::COPY_ROOM;
pub use markdown::{
    MarkdownBoxTables, MarkdownFonts, MarkdownLinkHosts, MarkdownListMarkers, MarkdownStyle, MarkdownView,
};
#[cfg(feature = "math")]
pub use math::MathView;
pub use number_view::*;
pub use plot_view::PlotView;
pub use point_view::PointView;
pub use question::Question;
#[cfg(feature = "gpu")]
pub use resize_grip::ResizeGrip;
pub use tab_row::{RowTab, TabRow, TabRowColors, TabRowStyle};
pub use tab_shell::{TAB_BAR_HEIGHT, Tab, TabBar, TabColors, TabShell};
#[cfg(feature = "gpu")]
pub use window_buttons::{WindowButtons, WindowButtonsColors};
