//! One error class after multi-byte text: the column in the diagnostic is a
//! character count, the span in the store is a byte offset, and they disagree.
#![allow(dead_code, unused_variables)]

// Café, 日本語, 🦀: the comment above the error is what shifts the columns.
pub fn jalapeño(café: u32) -> u32 {
    let résumé = café + "日本語"; //~ ERROR E0277
    résumé
}
