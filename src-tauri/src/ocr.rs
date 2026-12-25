//! OCR: the text of a photo or a scanned page, read on this computer with two engines, each doing what it is best at.
//! 0. A photo of paper is cleaned first: UVDoc (run by ONNX Runtime) flattens the page, and
//!    photo_prep takes out the shadows. Flattening harms pages that are already flat, so a scan is
//!    read as it is, and a photo is read both ways: the better reading is kept.
//! 1. PaddleOCR's detector (PP-OCRv6 small, run by ONNX Runtime) finds the text lines, even on a
//!    tilted or curved photo. Tesseract's own page layout loses whole lines there.
//! 2. Tesseract reads each line, in Arabic and in French, and ocr_merge keeps the best reading of
//!    each word. PaddleOCR's Arabic reader drops the numbers and Latin letters
//!    inside Arabic lines (CIN, phone, RIB), so it is not used.
//! 3. ocr_layout puts the words and lines in reading order.
//!
//! The models are files the app ships in `ocr/` (see scripts/fetch-ocr.mjs); nothing is downloaded here.

use crate::file_info::FileError;
use crate::ocr_layout::{self, LineBox, Word};
use crate::ocr_merge::{self, Reading};
use crate::photo_prep;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader, Luma};
use oar_ocr::predictors::{
    DocumentRectificationPredictor, TextDetectionConfig, TextDetectionPredictor,
};
use oar_ocr::processors::LimitType;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tesseract_rs::{TessPageIteratorLevel, TessPageSegMode, TesseractAPI};

const DETECTOR_FILE: &str = "pp-ocrv6_small_det.onnx";
const FLATTENER_FILE: &str = "uvdoc.onnx";
const ARABIC: &str = "ara";
const FRENCH: &str = "fra";
/// Tesseract's "use the engine the language file was made for".
const DEFAULT_ENGINE: i32 = 3;
/// Longest side of the image given to the detector, in pixels.
const DETECTOR_SIDE: u32 = 960;
/// Lines the detector is less sure about are dropped. A curved line only fills part of its box, which
/// lowers its mark: at the usual 0.6, whole lines went missing.
const MIN_LINE_MARK: f32 = 0.45;
/// Margin kept around a line, as a share of its height: enough for the dots of Arabic letters,
/// too little to catch the next line.
const LINE_MARGIN: f32 = 0.12;
/// Shorter lines are enlarged to this height (pixels) before they are read.
const MIN_LINE_HEIGHT: f32 = 60.0;
/// Lines read at the same time. Each reader holds its own copy of the language models in memory.
const MAX_READERS: usize = 6;
/// Under this line height (pixels), reading mistakes become frequent, enlarged or not.
const SMALL_LINE: f32 = 25.0;
/// A word scoring this or less adds nothing to the worth of a reading.
const WORTHLESS: f32 = 50.0;
/// Longest side, in pixels, of the picture shown to the user.
const PICTURE_SIDE: u32 = 2000;
const PICTURE_QUALITY: u8 = 85;

/// The engines, loaded on the first photo and kept for the next ones.
struct Engine {
    detector: TextDetectionPredictor,
    flattener: DocumentRectificationPredictor,
    languages: Languages,
    /// Readers not in use. Tesseract reads one line at a time, so each thread takes its own.
    idle: Mutex<Vec<Reader>>,
}

/// The language files, given to Tesseract from memory: on Windows it can't open a path with accents
/// (C:\Users\Élodie) or in the long form (\\?\C:\…) Tauri gives.
struct Languages {
    arabic: Vec<u8>,
    french: Vec<u8>,
}

struct Reader {
    arabic: TesseractAPI,
    french: TesseractAPI,
}

/// If loading failed (models missing), it stays failed until the app restarts, as for pdfium.
static ENGINE: OnceLock<Option<Engine>> = OnceLock::new();

fn engine(candidate_dirs: &[PathBuf]) -> Result<&'static Engine, FileError> {
    ENGINE
        .get_or_init(|| candidate_dirs.iter().find_map(|dir| Engine::load(dir)))
        .as_ref()
        .ok_or(FileError::OcrEngineMissing)
}

impl Engine {
    fn load(dir: &Path) -> Option<Engine> {
        let detector = TextDetectionPredictor::builder()
            .with_config(TextDetectionConfig {
                unclip_ratio: 2.0,
                box_threshold: MIN_LINE_MARK,
                limit_side_len: Some(DETECTOR_SIDE),
                limit_type: Some(LimitType::Max),
                ..Default::default()
            })
            .build(dir.join(DETECTOR_FILE).as_path())
            .ok()?;
        let flattener = DocumentRectificationPredictor::builder()
            .build(dir.join(FLATTENER_FILE).as_path())
            .ok()?;
        // Opening one reader now finds a missing language file before the first line.
        let language = |name: &str| std::fs::read(dir.join(format!("{name}.traineddata"))).ok();
        let languages = Languages {
            arabic: language(ARABIC)?,
            french: language(FRENCH)?,
        };
        let reader = Reader::open(&languages)?;
        Some(Engine {
            detector,
            flattener,
            languages,
            idle: Mutex::new(vec![reader]),
        })
    }

    /// The page as if it had been laid flat on a scanner.
    fn flatten(&self, photo: &DynamicImage) -> Result<GrayImage, FileError> {
        let flat = self
            .flattener
            .predict_refs(&[&photo.to_rgb8()])
            .map_err(|_| FileError::Unreadable)?;
        let page = flat.images.into_iter().next();
        page.map(|page| DynamicImage::ImageRgb8(page).into_luma8())
            .ok_or(FileError::Unreadable)
    }

    fn find_lines(&self, photo: &DynamicImage) -> Result<Vec<LineBox>, FileError> {
        let found = self
            .detector
            .predict_refs(&[&photo.to_rgb8()])
            .map_err(|_| FileError::Unreadable)?;
        Ok(found
            .detections
            .iter()
            .flatten()
            .filter_map(|d| match d.bbox.points.as_slice() {
                [a, b, c, d] => Some(LineBox([a, b, c, d].map(|p| [p.x, p.y]))),
                _ => None,
            })
            .collect())
    }

    fn take_reader(&self) -> Option<Reader> {
        let idle = self.idle.lock().ok()?.pop();
        idle.or_else(|| Reader::open(&self.languages))
    }

    fn give_back(&self, reader: Reader) {
        if let Ok(mut idle) = self.idle.lock() {
            idle.push(reader);
        }
    }
}

impl Reader {
    fn open(languages: &Languages) -> Option<Reader> {
        let open = |file: &[u8], name: &str| {
            let api = TesseractAPI::new();
            let size = file.len().try_into().ok()?;
            api.init_5(file, size, name, DEFAULT_ENGINE, &[]).ok()?;
            Some(api)
        };
        Some(Reader {
            arabic: open(&languages.arabic, ARABIC)?,
            french: open(&languages.french, FRENCH)?,
        })
    }

    /// Reads the line in Arabic and in French, then keeps the best of both (see ocr_merge).
    fn read(&self, line: &GrayImage) -> Vec<Word> {
        // "Single line" mode reads best, but it sometimes returns nothing for a perfectly clear
        // line. "Raw line" mode always reads something, with more mistakes: it is the second try.
        let first_try = |api| words_in_mode(api, line, TessPageSegMode::PSM_SINGLE_LINE);
        let second_try = |api| words_in_mode(api, line, TessPageSegMode::PSM_RAW_LINE);

        let mut arabic = first_try(&self.arabic);
        if ocr_merge::is_surely_arabic(&arabic) {
            return ocr_merge::choose(arabic, Vec::new());
        }
        let mut french = first_try(&self.french);
        if ocr_merge::is_poor(&arabic, &french) {
            arabic = ocr_merge::improve(arabic, second_try(&self.arabic));
            // Finding no French at all in a line that reads well in Arabic is an answer.
            if !french.is_empty() || !ocr_merge::is_good(&arabic) {
                french = ocr_merge::improve(french, second_try(&self.french));
            }
        }
        ocr_merge::choose(arabic, french)
    }
}

fn words_in_mode(api: &TesseractAPI, line: &GrayImage, mode: TessPageSegMode) -> Vec<Reading> {
    let (width, height) = (line.width() as i32, line.height() as i32);
    let read = || {
        api.set_page_seg_mode(mode)?;
        api.set_image(line.as_raw(), width, height, 1, width)?;
        api.recognize()?;
        api.get_iterator()
    };
    let Ok(words) = read() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    loop {
        if let Ok((text, left, _, right, _, confidence)) = words.get_current_word() {
            let text = ocr_layout::clean_word(&text);
            if !text.is_empty() {
                let bare = text.trim_matches(|c: char| !c.is_alphanumeric());
                out.push(Reading {
                    known: api.is_valid_word(bare).unwrap_or(false),
                    left: left as f32,
                    right: right as f32,
                    confidence,
                    text,
                });
            }
        }
        if !matches!(words.next(TessPageIteratorLevel::RIL_WORD), Ok(true)) {
            return ocr_merge::tidy(out);
        }
    }
}

/// What is being done to a photo, to show the user the work as it happens. When a photo is read in
/// two versions, only one of them is shown: the flattened one, nearly always the one kept.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "step")]
pub enum Step {
    /// Opening it and, for a photo of paper, taking out the curves and shadows.
    Prepare,
    /// The picture is ready, and the text lines are being looked for on it.
    Find {
        cleaning: Cleaning,
        width: u32,
        height: u32,
        /// As a JPEG file, asked for on its own (see extract::photo_as_read).
        #[serde(skip)]
        picture: Arc<Vec<u8>>,
    },
    /// The lines found on that picture, from the top down. `total` also counts those of the version
    /// not shown.
    Read { lines: Vec<Corners>, total: usize },
    /// One more line was read. `index` is its place in `lines`, or none for the version not shown.
    Line {
        index: Option<usize>,
        text: String,
        done: usize,
    },
}

/// Top left, top right, bottom right, bottom left, in pixels of the picture shown.
type Corners = [[f32; 2]; 4];

/// How the photo was cleaned before the reading that was kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Cleaning {
    /// A scan or a screenshot: read as it is.
    None,
    /// Shadows taken out.
    Light,
    /// Page flattened, and shadows taken out.
    FlatAndLight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trust {
    /// No word is doubtful. A mistake is still possible, so the user is never told it is correct.
    Good,
    /// At least one word is doubtful.
    Check,
    /// Something is there, but no word could be read.
    Unread,
}

/// One line found on the photo, to show the user what was read and where.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadLine {
    pub corners: Corners,
    pub trust: Trust,
    pub text: String,
    /// The doubtful words of the line, for the user to compare with the photo.
    pub doubts: Vec<String>,
}

/// The picture that was read (the photo once cleaned), and the lines found on it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoView {
    pub cleaning: Cleaning,
    pub width: u32,
    pub height: u32,
    /// In reading order, then those where no word could be read.
    pub lines: Vec<ReadLine>,
    /// As a JPEG file. Sent on its own (see extract::photo_as_read): too big for JSON.
    #[serde(skip)]
    pub picture: Arc<Vec<u8>>,
}

/// What was read on a photo.
pub struct PhotoText {
    pub text: String,
    /// The letters are so small that more mistakes are to be expected.
    pub too_small: bool,
    pub view: PhotoView,
}

/// One version of the photo, cleaned in its own way, and the lines found on it.
struct Version {
    cleaning: Cleaning,
    photo: DynamicImage,
    boxes: Vec<LineBox>,
}

/// The text of one photo or scanned page, in reading order. Empty when no text is found on it.
pub fn read_photo(
    open: impl FnOnce() -> Result<DynamicImage, FileError>,
    model_dirs: &[PathBuf],
    on_step: &(dyn Fn(Step) + Sync),
) -> Result<PhotoText, FileError> {
    on_step(Step::Prepare);
    let engine = engine(model_dirs)?;
    let photo = open()?;
    let gray = photo.to_luma8();
    let versions = if photo_prep::is_evenly_lit(&gray) {
        vec![(Cleaning::None, photo)]
    } else {
        let clean = |page: &GrayImage| DynamicImage::ImageLuma8(photo_prep::even_light(page));
        vec![
            (Cleaning::Light, clean(&gray)),
            (Cleaning::FlatAndLight, clean(&engine.flatten(&photo)?)),
        ]
    };

    let shown = versions.len() - 1;
    let mut picture = Picture::of(&versions[shown].1)?;
    on_step(Step::Find {
        cleaning: versions[shown].0,
        width: picture.width,
        height: picture.height,
        picture: picture.jpeg.clone(),
    });
    let mut versions = versions
        .into_iter()
        .map(|(cleaning, photo)| {
            let mut boxes = engine.find_lines(&photo)?;
            ocr_layout::sort_top_down(&mut boxes);
            Ok(Version {
                cleaning,
                photo,
                boxes,
            })
        })
        .collect::<Result<Vec<_>, FileError>>()?;

    let lines = versions[shown].boxes.iter();
    on_step(Step::Read {
        lines: lines.map(|line| picture.corners(line)).collect(),
        total: versions.iter().map(|v| v.boxes.len()).sum(),
    });
    let done = AtomicUsize::new(0);
    let on_line = |version: usize, index: usize, words: &[Word]| {
        let is_shown = version == shown;
        on_step(Step::Line {
            index: is_shown.then_some(index),
            text: if is_shown {
                ocr_layout::line_text(words.to_vec())
            } else {
                String::new()
            },
            done: done.fetch_add(1, Ordering::Relaxed) + 1,
        });
    };
    let mut words = read_lines(engine, &versions, &on_line)?;

    let best = (0..versions.len())
        .rev() // For equal readings, the last one looked at is kept: the less changed picture.
        .max_by(|a, b| worth(&words[*a]).total_cmp(&worth(&words[*b])))
        .ok_or(FileError::Unreadable)?;
    if best != shown {
        picture = Picture::of(&versions[best].photo)?;
    }
    Ok(photo_text(
        versions.swap_remove(best),
        words.swap_remove(best),
        picture,
    ))
}

/// How much text was read, and how well. A version where lines went missing is worth less, even if
/// the lines that are left read perfectly.
fn worth(lines: &[Vec<Word>]) -> f32 {
    lines
        .iter()
        .flatten()
        .map(|w| w.text.chars().count() as f32 * (w.score - WORTHLESS).max(0.0))
        .sum()
}

/// How well a line was read, and its doubtful words. Dots and dashes are often marks on the paper: a
/// doubtful one says nothing about the line.
fn trust(words: &[Word]) -> (Trust, Vec<String>) {
    let mut real = words
        .iter()
        .filter(|w| w.text.chars().any(char::is_alphanumeric))
        .peekable();
    if real.peek().is_none() {
        return (Trust::Unread, Vec::new());
    }
    let doubts: Vec<String> = real
        .filter(|w| w.score < ocr_merge::POOR)
        .map(|w| w.text.clone())
        .collect();
    let trust = if doubts.is_empty() {
        Trust::Good
    } else {
        Trust::Check
    };
    (trust, doubts)
}

fn photo_text(version: Version, words: Vec<Vec<Word>>, picture: Picture) -> PhotoText {
    let Version {
        cleaning, boxes, ..
    } = version;
    let mut lines: Vec<Option<ReadLine>> = boxes
        .iter()
        .zip(&words)
        .map(|(line, words)| {
            let (trust, doubts) = trust(words);
            Some(ReadLine {
                corners: picture.corners(line),
                trust,
                doubts,
                text: ocr_layout::line_text(words.clone()),
            })
        })
        .collect();
    let too_small = middle_height(&boxes).is_some_and(|height| height < SMALL_LINE);
    let (text, order) = ocr_layout::page_text(boxes.into_iter().zip(words).collect());
    let mut in_order: Vec<ReadLine> = order.iter().filter_map(|&i| lines[i].take()).collect();
    in_order.extend(lines.into_iter().flatten());
    PhotoText {
        too_small,
        text,
        view: PhotoView {
            cleaning,
            width: picture.width,
            height: picture.height,
            lines: in_order,
            picture: picture.jpeg,
        },
    }
}

/// A photo as shown to the user: smaller when it is very large.
struct Picture {
    jpeg: Arc<Vec<u8>>,
    width: u32,
    height: u32,
    /// Its size compared with the photo's.
    scale: f32,
}

impl Picture {
    fn of(photo: &DynamicImage) -> Result<Picture, FileError> {
        let longest = photo.width().max(photo.height());
        let scale = (PICTURE_SIDE as f32 / longest as f32).min(1.0);
        // JPEG has no transparency, which a PNG screenshot can have.
        let small = if scale < 1.0 {
            photo.thumbnail(PICTURE_SIDE, PICTURE_SIDE).to_rgb8()
        } else {
            photo.to_rgb8()
        };
        let (width, height) = small.dimensions();
        let mut jpeg = Vec::new();
        small
            .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, PICTURE_QUALITY))
            .map_err(|_| FileError::Unreadable)?;
        Ok(Picture {
            jpeg: Arc::new(jpeg),
            width,
            height,
            scale,
        })
    }

    fn corners(&self, line: &LineBox) -> Corners {
        line.0.map(|corner| corner.map(|v| v * self.scale))
    }
}

/// The height of most lines, in pixels of the photo.
fn middle_height(boxes: &[LineBox]) -> Option<f32> {
    let mut heights: Vec<f32> = boxes.iter().map(LineBox::height).collect();
    heights.sort_by(f32::total_cmp);
    heights.get(heights.len() / 2).copied()
}

/// Opens a photo the right way up: phones store photos sideways with a note saying how to turn them.
pub fn open_photo(path: &Path) -> Result<DynamicImage, FileError> {
    let open = || -> image::ImageResult<DynamicImage> {
        // The format comes from the file's content, as in file_info, not from its name.
        let mut decoder = ImageReader::open(path)?
            .with_guessed_format()?
            .into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut photo = DynamicImage::from_decoder(decoder)?;
        photo.apply_orientation(orientation);
        Ok(photo)
    };
    open().map_err(|_| FileError::Unreadable)
}

/// Reads every line of every version, several at a time. `on_line` is told the version, the line and
/// its words. The result has one entry per version, then per box, in the same order.
fn read_lines(
    engine: &Engine,
    versions: &[Version],
    on_line: &(dyn Fn(usize, usize, &[Word]) + Sync),
) -> Result<Vec<Vec<Vec<Word>>>, FileError> {
    let photos: Vec<GrayImage> = versions.iter().map(|v| v.photo.to_luma8()).collect();
    // The versions advance together, from the top down, so the user sees the page being read
    // during the whole wait and not only half of it.
    let longest = versions.iter().map(|v| v.boxes.len()).max().unwrap_or(0);
    let jobs: Vec<(usize, usize)> = (0..longest)
        .flat_map(|line| (0..versions.len()).map(move |version| (version, line)))
        .filter(|&(version, line)| line < versions[version].boxes.len())
        .collect();

    // One core is left free so the computer stays responsive.
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let readers = (cores - 1).clamp(1, MAX_READERS).min(jobs.len());

    let next = AtomicUsize::new(0);
    let unread = versions.iter().map(|v| vec![Vec::new(); v.boxes.len()]);
    let results: Mutex<Vec<Vec<Vec<Word>>>> = Mutex::new(unread.collect());
    std::thread::scope(|scope| {
        for _ in 0..readers {
            scope.spawn(|| {
                let Some(reader) = engine.take_reader() else {
                    return;
                };
                while let Some(&(version, line)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let image = cut_line(&photos[version], &versions[version].boxes[line]);
                    let words = reader.read(&image);
                    on_line(version, line, &words);
                    if let Ok(mut results) = results.lock() {
                        results[version][line] = words;
                    }
                }
                engine.give_back(reader);
            });
        }
    });
    // Lines are only left unread if no reader could be opened at all.
    if next.load(Ordering::Relaxed) < jobs.len() {
        return Err(FileError::OcrEngineMissing);
    }
    results.into_inner().map_err(|_| FileError::Unreadable)
}

/// Cuts a line out of the photo and straightens it, with a small margin around it.
fn cut_line(photo: &GrayImage, line: &LineBox) -> GrayImage {
    let (width, height) = (line.width().max(1.0), line.height().max(1.0));
    let margin = LINE_MARGIN * height;
    let (full_width, full_height) = (width + 2.0 * margin, height + 2.0 * margin);
    let zoom = (MIN_LINE_HEIGHT / full_height).max(1.0);
    let out_width = (full_width * zoom).round().max(1.0) as u32;
    let out_height = (full_height * zoom).round().max(1.0) as u32;

    let [top_left, top_right, bottom_right, bottom_left] = line.0;
    GrayImage::from_fn(out_width, out_height, |x, y| {
        // Position inside the box: 0..1 between its edges, a little outside in the margin.
        let u = ((x as f32 + 0.5) / zoom - margin) / width;
        let v = ((y as f32 + 0.5) / zoom - margin) / height;
        let at = |i: usize| {
            let top = top_left[i] + (top_right[i] - top_left[i]) * u;
            let bottom = bottom_left[i] + (bottom_right[i] - bottom_left[i]) * u;
            top + (bottom - top) * v
        };
        Luma([sample(photo, at(0) - 0.5, at(1) - 0.5)])
    })
}

/// The gray level between four pixels; white outside the photo.
fn sample(photo: &GrayImage, x: f32, y: f32) -> u8 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let pixel = |x: f32, y: f32| {
        if x < 0.0 || y < 0.0 {
            return 255.0;
        }
        photo
            .get_pixel_checked(x as u32, y as u32)
            .map_or(255.0, |p| f32::from(p.0[0]))
    };
    let top = pixel(x0, y0) * (1.0 - fx) + pixel(x0 + 1.0, y0) * fx;
    let bottom = pixel(x0, y0 + 1.0) * (1.0 - fx) + pixel(x0 + 1.0, y0 + 1.0) * fx;
    (top * (1.0 - fy) + bottom * fy).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_doubtful_words_of_a_line() {
        let word = |text: &str, score| Word {
            text: text.into(),
            left: 0.0,
            score,
        };
        let line = [word("Loyer", 100.0), word("9500", 1.0), word("--", 1.0)];
        assert_eq!(trust(&line), (Trust::Check, vec!["9500".to_string()]));
        assert_eq!(trust(&line[..1]), (Trust::Good, vec![]));
        assert_eq!(trust(&line[2..]), (Trust::Unread, vec![]));
    }
}
