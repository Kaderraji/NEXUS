pub mod app_registry;
pub mod coordinator;
pub mod events;
pub mod instance_lock;
pub mod lifecycle;
pub mod window_manager;

pub use app_registry::{AppRegistry, Committed};
pub use instance_lock::InstanceLock;
pub use lifecycle::AppState;
