//! The fields of the index.

use crate::tokens::Words;
use tantivy::{
    Index,
    schema::{FAST, Field, INDEXED, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions},
};

const TOKENIZER: &str = "words";

#[derive(Clone, Copy)]
pub struct Fields {
    pub url: Field,
    /// The host and every name above it, for `site:`.
    pub sites: Field,
    pub title: Field,
    pub headings: Field,
    /// What other sites call this page in their links.
    pub anchors: Field,
    pub url_words: Field,
    pub description: Field,
    pub body: Field,
    /// The names of a page, each as one word: what other sites call it, and for a front page
    /// the name of its site.
    pub names: Field,
    pub lang: Field,
    pub adult: Field,
    pub published: Field,
    /// The facts that do not depend on the search, as JSON.
    pub facts: Field,
    /// One number from those facts, for the first choice of pages.
    pub standing: Field,
    /// Where the text of the page is, for `texts::Texts`.
    pub text_at: Field,
}

pub fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let words = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(TOKENIZER)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let fields = Fields {
        url: b.add_text_field("url", STRING | STORED),
        sites: b.add_text_field("sites", STRING),
        title: b.add_text_field("title", words.clone() | STORED),
        headings: b.add_text_field("headings", words.clone()),
        anchors: b.add_text_field("anchors", words.clone()),
        url_words: b.add_text_field("url_words", words.clone()),
        description: b.add_text_field("description", words.clone() | STORED),
        body: b.add_text_field("body", words),
        names: b.add_text_field("names", STRING),
        lang: b.add_text_field("lang", STRING | STORED),
        adult: b.add_bool_field("adult", INDEXED),
        published: b.add_i64_field("published", INDEXED | FAST | STORED),
        facts: b.add_text_field("facts", STORED),
        standing: b.add_f64_field("standing", FAST),
        text_at: b.add_u64_field("text_at", STORED),
    };
    (b.build(), fields)
}

pub fn register(index: &Index) {
    index.tokenizers().register(TOKENIZER, Words);
}
