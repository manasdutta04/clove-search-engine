//! Every number of the ranking that can be tuned, in one place. See docs/ranking.md.

macro_rules! weights {
    ($($(#[$doc:meta])* $name:ident: $value:literal,)*) => {
        #[derive(Debug, Clone, PartialEq)]
        pub struct Weights { $($(#[$doc])* pub $name: f32,)* }

        impl Default for Weights {
            fn default() -> Self { Weights { $($name: $value,)* } }
        }

        impl Weights {
            pub const NAMES: &[&str] = &[$(stringify!($name)),*];

            pub fn get(&self, name: &str) -> Option<f32> {
                match name {
                    $(stringify!($name) => Some(self.$name),)*
                    _ => None,
                }
            }

            /// Changes one weight. Returns whether there is one with this name.
            pub fn set(&mut self, name: &str, value: f32) -> bool {
                match name {
                    $(stringify!($name) => self.$name = value,)*
                    _ => return false,
                }
                true
            }
        }
    };
}

weights! {
    title: 2.25,
    anchors: 2.5,
    headings: 1.4,
    address: 1.6,
    body: 1.0,
    /// What the places after the best one add.
    others: 0.25,
    pair_title: 2.0,
    pair_body: 1.0,
    /// For a page whose name is the search.
    named: 15.0,
    exact_title: 1.6,
    words_in_title: 1.2,
    /// For the share of the search that the title and the address have.
    title_share: 0.5,
    /// For another form of a word, compared to the word itself.
    form: 0.7,
    /// For a site of the country that is in the search.
    country: 4.0,
    /// For pages that miss a word of the search.
    missing: 0.6,
    /// For pages with instructions, if the search asks how to do something.
    how_to: 1.25,
    /// For articles of an encyclopedia, if the search asks how to do something.
    how_to_article: 0.6,
    /// For the sites of governments, if the search is about a public service.
    service: 2.0,
    /// For the office that issues the document in the search.
    office: 2.0,
    /// For the offices of another country than the search names.
    foreign: 0.25,
    /// For other pages that do not name the country, if the search is about a public service.
    elsewhere: 0.6,
    called: 0.8,
    also: 1.1,
    /// For the site that an article with the name names as the official one.
    official: 2.2,
    /// For the site of the only person who goes by the name in `who is ann`.
    only_person: 6.0,
    /// For the page of a service whose official address shows no page.
    service_page: 5.0,
    /// For the front page of the site in a search such as `irctc login`.
    visit: 1.5,
    /// For a translated page of a site that also has one in English that fits.
    translation: 0.4,
    front_page: 1.8,
    front_page_trust: 1.5,
    /// How strongly the standing of a page counts: 0 not at all, 1 fully.
    standing: 0.75,
    same_site: 0.75,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_have_names() {
        let mut w = Weights::default();
        assert!(w.set("title", 9.0) && w.get("title") == Some(9.0));
        assert!(!w.set("example.org", 9.0));
        assert!(Weights::NAMES.iter().all(|n| w.set(n, 1.0)));
    }
}
