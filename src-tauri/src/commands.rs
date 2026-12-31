mod debug;
mod rule_plan;
pub use debug::*;
mod external;
pub use external::*;
mod filesystem;
pub use filesystem::*;
mod folder_rule_presets;
pub use folder_rule_presets::*;
mod item_types;
pub use item_types::*;
mod items;
pub use items::*;
mod rules;
pub use rules::*;
mod scan;
pub use scan::*;
mod tags;
pub use tags::*;
mod covers;
pub use covers::*;

#[cfg(test)]
mod tests;

pub(crate) mod undo;
pub use undo::*;
mod transfer;
pub use transfer::*;
mod tag_groups;
pub use tag_groups::*;

pub(crate) fn exclusive_for_policy() -> anyhow::Result<std::sync::MutexGuard<'static, ()>> {
    transfer::exclusive()
}
