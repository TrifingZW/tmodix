//! 基础 UI 组件：与业务无关、可复用，统一遵循 Material Design 3。

mod button;
mod data;
mod field;
mod icon;
mod navigation;
mod overlay;
mod surface;

pub use button::{Button, ButtonVariant, IconButton};
pub use data::{ConsoleLine, ConsoleSurface, ConsoleTone, DataTable};
pub use field::{InputKind, SelectField, Switch, TextArea, TextField};
pub use icon::{Icon, IconName};
pub use navigation::{NavItem, NavigationBar, TopAppBar};
pub use overlay::{Dialog, DialogActions, Snackbar, SnackbarVariant};
pub use surface::{
    Banner, BannerVariant, Card, CardVariant, Chip, ChipVariant, Divider, EmptyState, ListItem,
    ProgressIndicator, PropertyItem, PropertyList,
};
