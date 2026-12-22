//! Openheim game logic. Knows nothing about windows or GPUs.
pub mod body;
pub mod building;
pub mod content;
pub mod creatures;
pub mod inventory;
pub mod math;
pub mod save;
pub mod seats;
pub mod shape;
pub mod sim;
/// The rounded 6.283 is deliberate: it keeps seeds identical to the JS prototype.
#[allow(clippy::approx_constant)]
pub mod terrain;
pub mod wilds;
