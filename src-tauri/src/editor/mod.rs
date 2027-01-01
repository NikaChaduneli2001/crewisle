//! What the editor over the whole window needs beyond reading and saving a file: the branches and
//! what they hold, the search in all files, making and moving files, and committing.
//!
//! All of it goes by an agent, in whose folder the editor is open.

pub mod branches;
pub mod commit;
pub mod files;
mod message;
pub mod search;

/// A project of its own for each test, in a folder with an apostrophe and a space.
#[cfg(test)]
mod testing;
