//! Counts shown on the Statistics tab of the document properties (spec 4ZC). Computed from the
//! document when asked; Publisher's files do not store them.

use crate::model::{Document, Paragraph, Shape, ShapeKind};
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Statistics {
    pub pages: usize,
    pub master_pages: usize,
    pub stories: usize,
    pub paragraphs: usize,
    pub words: usize,
    /// Characters without spaces.
    pub characters: usize,
    pub characters_with_spaces: usize,
    pub text_boxes: usize,
    pub pictures: usize,
    pub tables: usize,
    pub other_shapes: usize,
}

impl Statistics {
    fn add_text(&mut self, paragraphs: &[Paragraph]) {
        for p in paragraphs {
            let t = p.text();
            self.paragraphs += 1;
            self.words += t.split_whitespace().count();
            self.characters += t.chars().filter(|c| !c.is_whitespace()).count();
            self.characters_with_spaces += t.chars().count();
        }
    }
}

impl Document {
    /// Counts of the pages, text and objects of the publication (master pages' shapes are not
    /// counted; the text of a chain of linked boxes is counted once).
    pub fn statistics(&self) -> Statistics {
        let mut s = Statistics { pages: self.pages.len(), master_pages: self.masters.len(), ..Default::default() };
        let in_story: HashSet<_> = self.stories.iter().flat_map(|st| st.frames.iter().copied()).collect();
        for st in &self.stories {
            s.stories += 1;
            s.text_boxes += st.frames.len();
            s.add_text(&st.paragraphs);
        }
        let shapes: Vec<&Shape> = self.pages.iter().flat_map(|p| p.shapes.iter()).collect();
        for sh in shapes {
            match &sh.kind {
                ShapeKind::TextBox { paragraphs } if !in_story.contains(&sh.id) => {
                    s.text_boxes += 1;
                    s.stories += 1;
                    s.add_text(paragraphs);
                }
                ShapeKind::TextBox { .. } | ShapeKind::Group => {}
                ShapeKind::Picture { .. } => s.pictures += 1,
                ShapeKind::Table { cells, .. } => {
                    s.tables += 1;
                    for c in cells {
                        s.add_text(&c.paragraphs);
                    }
                }
                _ => s.other_shapes += 1,
            }
        }
        s
    }
}
