//! Collects small free pictures for the best known articles of Wikipedia, with who made them.
//!
//! Only pictures under a free licence are taken. Wikipedia names them, and the licence is checked
//! again here. Each one is unpacked and made again as a small JPEG, so nothing that was sent is
//! passed on as it is. The limits are those of the robot policy of Wikimedia: one question at a
//! time, and two pictures at a time.

use crate::fetch::Fetcher;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, prelude::BASE64_STANDARD as STANDARD};
use clove_core::page::Page;
use image::{DynamicImage, ImageFormat, ImageReader, Limits, Rgba, RgbaImage, codecs::jpeg, imageops};
use scraper::{Html, Node};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Cursor, Write},
    path::Path,
    time::Duration,
};
use tokio::time::sleep;
use url::Url;

pub const NAME: &str = "photos.jsonl";
/// One of the few widths that Wikimedia keeps ready. Twice that at which it is shown.
const WIDTH: u32 = 250;
const HEIGHT: u32 = 320;
/// Wikimedia allows 10 questions a minute to those who do not say how to reach them, and 200 to others.
const PAUSE: Duration = Duration::from_millis(6200);
const PAUSE_IF_KNOWN: Duration = Duration::from_millis(400);
/// Most articles in one question.
const TOGETHER: usize = 50;
const MAX_ANSWER: usize = 8 << 20;
const MAX_PICTURE: usize = 2 << 20;

/// A picture and who has to be named for it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Photo {
    pub author: String,
    pub licence: String,
    pub licence_url: String,
    /// The page that describes the picture.
    pub page: String,
    pub width: u32,
    pub height: u32,
    #[serde(skip)]
    pub jpeg: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct Line {
    /// The address of the article.
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    photo: Option<Photo>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    jpeg: String,
}

/// An article that may get a picture.
pub struct Article {
    pub url: Url,
    pub title: String,
}

/// Every article that was asked for, with its picture if it has one.
pub fn read(path: &Path) -> Result<Box<dyn Iterator<Item = (String, Option<Photo>)>>> {
    if !path.exists() {
        return Ok(Box::new(std::iter::empty()));
    }
    let lines = BufReader::new(File::open(path)?).lines().map_while(Result::ok);
    // The last line may be cut off, if the program was stopped.
    Ok(Box::new(lines.filter_map(|line| {
        let line: Line = serde_json::from_str(&line).ok()?;
        let jpeg = STANDARD.decode(line.jpeg).ok()?;
        Some((line.url, line.photo.map(|p| Photo { author: tidy(&p.author), jpeg, ..p })))
    })))
}

/// Old uploads have a sentence of a program around the name.
fn tidy(author: &str) -> String {
    let name = author
        .strip_prefix("No machine-readable author provided.")
        .and_then(|rest| rest.split_once(" assumed (based on"))
        .map_or(author, |(name, _)| name);
    name.trim().trim_end_matches("~commonswiki").to_string()
}

const NOT: &[&str] = &[
    "sex",
    "sexual",
    "sexually",
    "sexuality",
    "erotic",
    "erotica",
    "porn",
    "pornographic",
    "pornography",
    "nude",
    "nudity",
    "naked",
    "topless",
    "penis",
    "vulva",
    "vagina",
    "clitoris",
    "scrotum",
    "testicle",
    "genital",
    "genitals",
    "genitalia",
    "breast",
    "breasts",
    "nipple",
    "buttocks",
    "anus",
    "anal",
    "masturbation",
    "orgasm",
    "ejaculation",
    "erection",
    "foreskin",
    "circumcision",
    "fetish",
    "bdsm",
    "bondage",
    "striptease",
    "prostitution",
    "brothel",
    "corpse",
    "cadaver",
    "autopsy",
    "decapitation",
    "beheading",
    "mutilation",
    "lynching",
    "torture",
    "gangrene",
    "necrosis",
    "dismemberment",
    "self-harm",
    "castration",
    "miscarriage",
    "abortion",
    "hentai",
];

/// Only in the name of an article or a picture. In a text they are too common.
const NOT_IN_A_NAME: &[&str] = &[
    "bodies",
    "concentration",
    "corpses",
    "crimes",
    "executed",
    "execution",
    "executioner",
    "executions",
    "extermination",
    "garrote",
    "genocide",
    "gibbeting",
    "gunshot",
    "hanged",
    "holocaust",
    "hostages",
    "injury",
    "killed",
    "killing",
    "killings",
    "leprosy",
    "massacre",
    "massacres",
    "nudes",
    "pus",
    "skulls",
    "smallpox",
    "suicide",
    "ulcer",
    "victims",
    "wound",
    "wounded",
];

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '-')
}

/// The box with the picture comes up unasked, also for children. So articles about sex and gore get
/// none. This leaves out some harmless ones too.
pub fn suits_everybody(page: &Page) -> bool {
    let first = page.body.lines().next().unwrap_or("");
    let text = format!("{} {} {first}", page.title, page.description).to_lowercase();
    !words(&text).any(|w| NOT.contains(&w))
}

/// The article can be harmless and its picture not, so the names of both are looked at too.
pub fn is_calm(article: &str, photo: &Photo) -> bool {
    let name = |address: &str| {
        let last = address.rsplit('/').next().unwrap_or("");
        without_escapes(last).to_lowercase()
    };
    let names = format!("{} {}", name(article), name(&photo.page));
    !words(&names).any(|w| NOT.contains(&w) || NOT_IN_A_NAME.contains(&w))
}

/// Good enough to find words: every escaped byte ends one.
fn without_escapes(text: &str) -> String {
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        out.push(' ');
        out.push_str(part.get(2..).unwrap_or(""));
    }
    out
}

/// Adds a picture that its owner gave for their own site.
pub fn add_own(folder: &Path, url: &Url, author: &str, picture: &[u8]) -> Result<()> {
    let (jpeg, width, height) = small(picture)?;
    let photo = Photo {
        author: author.to_string(),
        licence: "used with permission".into(),
        page: url.to_string(),
        width,
        height,
        ..Photo::default()
    };
    let line = Line { url: url.to_string(), photo: Some(photo), jpeg: STANDARD.encode(jpeg) };
    std::fs::create_dir_all(folder)?;
    let mut out = File::options().create(true).append(true).open(folder.join(NAME))?;
    // The line before may be cut off.
    out.write_all(format!("\n{}\n", serde_json::to_string(&line)?).as_bytes())?;
    Ok(())
}

/// Asks for the articles that are not in the folder yet. Returns how many pictures were found.
pub async fn collect(articles: Vec<Article>, folder: &Path, agent: &str) -> Result<usize> {
    let pause = if agent.contains("(+") { PAUSE_IF_KNOWN } else { PAUSE };
    fs::create_dir_all(folder).with_context(|| format!("cannot make {}", folder.display()))?;
    let path = folder.join(NAME);
    let known: HashSet<String> = read(&path)?.map(|(url, _)| url).collect();
    let mut out = OpenOptions::new().create(true).append(true).open(&path)?;
    // One question can only be about one language.
    let mut hosts: BTreeMap<String, Vec<Article>> = BTreeMap::new();
    for a in articles.into_iter().filter(|a| !known.contains(a.url.as_str())) {
        hosts.entry(a.url.host_str().unwrap_or("").to_string()).or_default().push(a);
    }
    tracing::info!("asking for {} articles, {} are known", hosts.values().map(Vec::len).sum::<usize>(), known.len());
    let fetcher = Fetcher::new(agent, false)?;
    let (mut asked, mut found) = (0, 0);
    for (host, articles) in hosts {
        let parts: Vec<&[Article]> = articles.chunks(TOGETHER).collect();
        let mut named = credits(&fetcher, pause, &host, parts[0]).await?;
        for (n, some) in parts.iter().enumerate() {
            // Two rows of pictures, and meanwhile the question about the next articles.
            let (one, two) = some.split_at(some.len() / 2);
            let next = async {
                match parts.get(n + 1) {
                    Some(next) => credits(&fetcher, pause, &host, next).await,
                    None => Ok(HashMap::new()),
                }
            };
            let (one, two, next) = tokio::join!(row(&fetcher, one, &named), row(&fetcher, two, &named), next);
            for (url, photo) in one.into_iter().chain(two) {
                found += usize::from(photo.is_some());
                let jpeg = photo.as_ref().map(|p| STANDARD.encode(&p.jpeg)).unwrap_or_default();
                let mut line = serde_json::to_string(&Line { url, photo, jpeg })?;
                line.push('\n');
                out.write_all(line.as_bytes())?;
            }
            named = next?;
            asked += some.len();
            if asked % 1000 == 0 {
                tracing::info!("{asked} articles asked for, {found} pictures");
            }
        }
    }
    Ok(found)
}

/// One picture after the other. What failed is left out, and asked for again the next time.
async fn row(
    fetcher: &Fetcher,
    some: &[Article],
    named: &HashMap<String, (Photo, Url)>,
) -> Vec<(String, Option<Photo>)> {
    let mut out = Vec::new();
    for a in some {
        let photo = match named.get(a.url.as_str()) {
            None => None,
            Some((photo, from)) => match picture(fetcher, from).await {
                Ok(got) => got.map(|(jpeg, width, height)| Photo { jpeg, width, height, ..photo.clone() }),
                Err(e) => {
                    tracing::debug!("{}: {e:#}", a.url);
                    continue;
                }
            },
        };
        out.push((a.url.to_string(), photo));
    }
    out
}

/// Waits as long as the server wants. Gives up if it stays busy.
async fn ask(fetcher: &Fetcher, url: &Url, max: usize) -> Result<Vec<u8>> {
    let mut wait = 5;
    for _ in 0..6 {
        match fetcher.patient(url, max).await {
            Ok((200, _, bytes)) => return Ok(bytes),
            Ok((429 | 500..=599, after, _)) => sleep(Duration::from_secs(after.unwrap_or(wait).clamp(1, 600))).await,
            Ok((status, ..)) => bail!("status {status}"),
            Err(e) => {
                tracing::debug!("{url}: {e:#}");
                sleep(Duration::from_secs(wait)).await;
            }
        }
        wait *= 3;
    }
    bail!("the server stays busy")
}

async fn question(fetcher: &Fetcher, pause: Duration, host: &str, about: &[(&str, &str)]) -> Result<Value> {
    let mut url = Url::parse(&format!("https://{host}/w/api.php"))?;
    url.query_pairs_mut()
        .extend_pairs([("action", "query"), ("format", "json"), ("formatversion", "2"), ("maxlag", "5")])
        .extend_pairs(about);
    for _ in 0..8 {
        sleep(pause).await;
        let answer: Value = serde_json::from_slice(&ask(fetcher, &url, MAX_ANSWER).await?)?;
        match answer["error"]["code"].as_str() {
            None => return Ok(answer),
            Some("maxlag" | "ratelimited") => sleep(Duration::from_secs(10)).await,
            Some(other) => bail!("Wikipedia says {other}"),
        }
    }
    bail!("Wikipedia stays busy")
}

/// The free picture of each article, and where a small copy is. By the address of the article.
async fn credits(
    fetcher: &Fetcher,
    pause: Duration,
    host: &str,
    some: &[Article],
) -> Result<HashMap<String, (Photo, Url)>> {
    let titles: Vec<&str> = some.iter().map(|a| a.title.as_str()).collect();
    let answer = question(
        fetcher,
        pause,
        host,
        &[
            ("prop", "pageimages"),
            ("piprop", "name"),
            ("pilicense", "free"),
            ("pilimit", "50"),
            ("redirects", "1"),
            ("titles", &titles.join("|")),
        ],
    )
    .await?;
    let files = files(&answer);
    let mut names: Vec<String> = files.values().map(|f| format!("File:{f}")).collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Ok(HashMap::new());
    }
    let answer = question(
        fetcher,
        pause,
        host,
        &[
            ("prop", "imageinfo"),
            ("iiprop", "url|extmetadata"),
            ("iiurlwidth", &WIDTH.to_string()),
            ("iiextmetadatafilter", "Artist|Attribution|LicenseShortName|LicenseUrl|NonFree|Restrictions"),
            ("titles", &names.join("|")),
        ],
    )
    .await?;
    let photos = photos(&answer);
    Ok(some
        .iter()
        .filter_map(|a| {
            let file = files.get(a.title.as_str())?;
            Some((a.url.to_string(), photos.get(file)?.clone()))
        })
        .collect())
}

fn list(answer: &Value, name: &str) -> Vec<Value> {
    answer["query"][name].as_array().cloned().unwrap_or_default()
}

/// The name of the picture for each title that was asked for.
fn files(answer: &Value) -> HashMap<String, String> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut files: HashMap<String, String> = HashMap::new();
    for page in list(answer, "pages") {
        if let Some(file) = page["pageimage"].as_str() {
            files.insert(text(&page["title"]), file.replace('_', " "));
        }
    }
    // The answer has the names that the articles have now.
    for name in ["redirects", "normalized"] {
        for moved in list(answer, name) {
            if let Some(file) = files.get(&text(&moved["to"])).cloned() {
                files.insert(text(&moved["from"]), file);
            }
        }
    }
    files
}

fn photos(answer: &Value) -> HashMap<String, (Photo, Url)> {
    let mut out = HashMap::new();
    for page in list(answer, "pages") {
        let info = &page["imageinfo"][0];
        let about = |name: &str| plain(info["extmetadata"][name]["value"].as_str().unwrap_or(""));
        let licence = about("LicenseShortName");
        let author = Some(about("Artist")).filter(|a| !a.is_empty()).unwrap_or_else(|| about("Attribution"));
        let nobody = author.is_empty();
        // Some have a whole story here. If nobody has to be named, it is better left out.
        let long = author.contains("://") || author.chars().count() > 70;
        let author = if long && needs_no_name(&licence) { String::new() } else { author };
        if !is_free(&licence) || !about("NonFree").is_empty() || (nobody && !needs_no_name(&licence)) {
            continue;
        }
        // Forbidden to show in some countries.
        if about("Restrictions").to_lowercase().contains("nazi") {
            continue;
        }
        let Some(mut from) = info["thumburl"].as_str().and_then(|u| Url::parse(u).ok()) else { continue };
        from.set_query(None);
        let ours = from.host_str().is_some_and(|h| h.ends_with(".wikimedia.org"));
        let Some(file) = page["title"].as_str().and_then(|t| t.split_once(':')).filter(|_| ours) else { continue };
        let link =
            |s: &str| if s.starts_with("https://") || s.starts_with("http://") { s.to_string() } else { "".into() };
        let photo = Photo {
            author: if author.chars().count() > 100 {
                author.chars().take(99).collect::<String>().trim_end().to_string() + "…"
            } else {
                author
            },
            licence_url: link(info["extmetadata"]["LicenseUrl"]["value"].as_str().unwrap_or("")),
            licence,
            page: link(info["descriptionurl"].as_str().unwrap_or("")),
            ..Photo::default()
        };
        // Without this page, nobody could check who made it.
        if !photo.page.is_empty() {
            out.insert(file.1.to_string(), (photo, from));
        }
    }
    out
}

fn needs_no_name(licence: &str) -> bool {
    let l = licence.to_lowercase();
    ["public domain", "pd", "cc0", "no restrictions"].iter().any(|s| l.starts_with(s))
}

/// Licences that let everybody show the picture if its maker is named.
fn is_free(licence: &str) -> bool {
    let l = licence.to_lowercase();
    let limits = l.contains("-nc") || l.contains("-nd");
    let free = ["cc by", "cc-by", "ogl", "attribution", "godl", "kogl type 1", "mit", "apache", "bsd"];
    needs_no_name(&l) || (!limits && free.iter().any(|s| l.starts_with(s)))
}

/// The visible text of a bit of HTML, on one line.
fn plain(html: &str) -> String {
    let parsed = Html::parse_fragment(html);
    let hidden = |n: ego_tree::NodeRef<Node>| {
        n.ancestors().filter_map(|a| a.value().as_element().cloned()).any(|e| {
            matches!(e.name(), "style" | "script")
                || e.attr("style").is_some_and(|s| s.replace(' ', "").contains("display:none"))
        })
    };
    let nodes = parsed.tree.root().descendants();
    let text: String =
        nodes.filter_map(|n| Some((n, n.value().as_text()?))).filter(|(n, _)| !hidden(*n)).map(|(_, t)| &**t).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// None if it is no picture that we can show.
async fn picture(fetcher: &Fetcher, url: &Url) -> Result<Option<(Vec<u8>, u32, u32)>> {
    let bytes = ask(fetcher, url, MAX_PICTURE).await?;
    Ok(tokio::task::spawn_blocking(move || small(&bytes).ok()).await?)
}

/// The picture as a small JPEG, with its width and height.
pub fn small(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let format = reader.format().context("no picture")?;
    ensure!([ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Gif, ImageFormat::WebP].contains(&format));
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    let mut picture = reader.decode()?;
    if picture.width() > WIDTH || picture.height() > HEIGHT {
        picture = picture.resize(WIDTH, HEIGHT, imageops::FilterType::Lanczos3);
    }
    let (width, height) = (picture.width(), picture.height());
    ensure!(width >= 40 && height >= 20, "too small to see anything");
    // Logos are often see-through, and made for white paper.
    let mut paper = RgbaImage::from_pixel(width, height, Rgba([255; 4]));
    imageops::overlay(&mut paper, &picture.to_rgba8(), 0, 0);
    let paper = DynamicImage::from(paper).to_rgb8();
    // A white logo cannot be seen on white.
    ensure!(paper.pixels().any(|p| p.0.iter().any(|c| *c < 200)), "nothing can be seen");
    let mut out = Vec::new();
    paper.write_with_encoder(jpeg::JpegEncoder::new_with_quality(&mut out, 78))?;
    Ok((out, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn info(title: &str, licence: &str, artist: &str) -> Value {
        json!({"title": title, "imageinfo": [{
            "thumburl": "https://thumb.wikimedia.org/a/250px-a.jpg?utm_source=x",
            "descriptionurl": "https://commons.wikimedia.org/wiki/File:A.jpg",
            "extmetadata": {
                "LicenseShortName": {"value": licence}, "Artist": {"value": artist},
                "LicenseUrl": {"value": "javascript:alert(1)"},
            },
        }]})
    }

    #[test]
    fn only_free_pictures_with_a_maker() {
        let pages = json!([
            info(
                "File:Good one.jpg",
                "CC BY-SA 4.0",
                "<a href='//x'>Ann</a> &amp; <span style='display: none'>no</span>Bo"
            ),
            info("File:Old.jpg", "Public domain", ""),
            info("File:Nobody.jpg", "CC BY 2.0", ""),
            info("File:Closed.jpg", "Fair use", "Ann"),
            info("File:Not for shops.jpg", "CC BY-NC 2.0", "Ann"),
        ]);
        let all = photos(&json!({"query": {"pages": pages}}));
        let mut names: Vec<&str> = all.keys().map(String::as_str).collect();
        names.sort();
        assert_eq!(names, ["Good one.jpg", "Old.jpg"]);
        let (photo, from) = &all["Good one.jpg"];
        assert_eq!((photo.author.as_str(), photo.licence.as_str()), ("Ann & Bo", "CC BY-SA 4.0"));
        assert_eq!(photo.licence_url, "");
        assert_eq!(from.as_str(), "https://thumb.wikimedia.org/a/250px-a.jpg");
    }

    #[test]
    fn follows_articles_that_were_renamed() {
        let found = files(&json!({"query": {
            "redirects": [{"from": "Bombay", "to": "Mumbai"}],
            "pages": [{"title": "Mumbai", "pageimage": "The_city.jpg"}, {"title": "Nothing"}],
        }}));
        assert_eq!(found["Bombay"], "The city.jpg");
        assert!(!found.contains_key("Nothing"));
    }

    #[test]
    fn every_picture_becomes_a_small_jpeg() {
        let make = |width, height, colour: [u8; 4]| {
            let mut out = Cursor::new(Vec::new());
            DynamicImage::from(RgbaImage::from_pixel(width, height, Rgba(colour)))
                .write_to(&mut out, ImageFormat::Png)
                .unwrap();
            out.into_inner()
        };
        let (jpeg, width, height) = small(&make(500, 1000, [200, 30, 30, 255])).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && width <= WIDTH && height == HEIGHT);
        assert!(small(&make(200, 200, [255, 255, 255, 255])).is_err());
        assert!(small(&make(200, 200, [0, 0, 0, 0])).is_err());
        assert!(small(&make(5000, 10, [0, 0, 0, 255])).is_err());
        assert!(small(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_err());
    }

    #[test]
    fn names_without_the_words_of_programs() {
        assert_eq!(
            tidy("No machine-readable author provided. Ann B~commonswiki assumed (based on copyright claims)."),
            "Ann B"
        );
        assert_eq!(tidy("Ann, no relation"), "Ann, no relation");
    }

    #[test]
    fn some_pictures_are_not_shown() {
        let calm = |article: &str, file: &str| {
            let page = format!("https://commons.wikimedia.org/wiki/File:{file}");
            is_calm(&format!("https://en.wikipedia.org/wiki/{article}"), &Photo { page, ..Photo::default() })
        };
        assert!(calm("Essex", "Essex_County_Hall.jpg") && calm("Endemism", "Orange-breasted_Sunbird.jpg"));
        assert!(!calm("Summary_justice", "Saigon_Execution.jpg"));
        assert!(!calm("Kidney", "Kidney_%E2%80%93_cortical%2Cnecrosis.jpg"));
        assert!(!calm("Nanjing_Massacre", "A.jpg"));
    }

    #[test]
    fn some_articles_get_no_picture() {
        let page = |title: &str, body: &str| Page { title: title.into(), body: body.into(), ..Page::default() };
        assert!(suits_everybody(&page("Essex", "A county in England.\nSexual health is mentioned later.")));
        assert!(!suits_everybody(&page("Human body part", "It is a part of the genitals.")));
        assert!(!suits_everybody(&page("Autopsy", "An examination.")));
    }

    #[test]
    fn the_file_gives_back_what_was_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NAME);
        let photo = Photo { author: "Ann".into(), ..Photo::default() };
        let one = Line { url: "https://a.org/1".into(), photo: Some(photo), jpeg: STANDARD.encode([1, 2]) };
        let none = Line { url: "https://a.org/2".into(), photo: None, jpeg: String::new() };
        let text = format!(
            "{}\n{}\n{{\"url\":\"cut",
            serde_json::to_string(&one).unwrap(),
            serde_json::to_string(&none).unwrap()
        );
        fs::write(&path, text).unwrap();
        let all: Vec<_> = read(&path).unwrap().collect();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].1.as_ref().map(|p| (p.author.as_str(), p.jpeg.clone())), Some(("Ann", vec![1, 2])));
        assert_eq!(all[1].1, None);
    }
}
