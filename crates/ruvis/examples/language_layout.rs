//! Offscreen system-font comparison. Run with `--out=target/languages` for PNGs
//! and logical pixel metrics, or with no arguments for raw CPU timings in JSON.
use ruvis::ui::{
    Change, Handle, Ink, ParagraphStyle, Scene, TextStyle, Visual, taffy, taffy::prelude::*,
};
use std::{fmt::Write, fs, path::Path, time::Instant};

const ROWS: &[(&str, &str)] = &[
    (
        "zh-Hans",
        "清晨的列车穿过山谷，沿着江边驶向城市。骨、直、令、雪",
    ),
    (
        "zh-Hant",
        "清晨的列車穿過山谷，沿著江邊駛向城市。骨、直、令、雪",
    ),
    (
        "ja",
        "朝の列車が渓谷を抜け、川に沿って街へ向かう。骨・直・令・雪",
    ),
    (
        "ko",
        "아침 열차가 계곡을 지나 강을 따라 도시로 향합니다. 서울역 08:35",
    ),
    (
        "en",
        "The first train leaves at 08:35. Take the footbridge to platform 4.",
    ),
    (
        "fr",
        "À l’aube, le train traverse la vallée. «\u{202f}Où est la gare\u{202f}?\u{202f}»",
    ),
    (
        "ar",
        "يُغادر القطار رقم A12 الساعة 08:35 من الرصيف ٤ إلى القاهرة.",
    ),
    ("he", "הרכבת לתל אביב (קו A12) יוצאת בשעה 08:35 מרציף 4."),
    ("th", "รถไฟขบวนแรกออกจากสถานีตอนเช้าและแล่นผ่านภูเขา"),
    ("lo", "ລົດໄຟຂະບວນທຳອິດອອກຈາກສະຖານີໃນຕອນເຊົ້າ"),
    ("my", "မနက်ခင်းမှာ ရထားက တောင်ကြားကို ဖြတ်သန်းသွားသည်။"),
    ("km", "រថភ្លើងដំបូងចាកចេញពីស្ថានីយនៅពេលព្រឹក។"),
    (
        "hi",
        "सुबह पहली रेलगाड़ी घाटी से होकर गुज़रती है। यात्री कृपया ध्यान दें।",
    ),
    ("bn", "সকালের প্রথম ট্রেনটি উপত্যকা পেরিয়ে শহরের দিকে যায়।"),
    ("ta", "காலை ரயில் பள்ளத்தாக்கைக் கடந்து நகரத்தை நோக்கிச் செல்கிறது."),
    (
        "en-Latn",
        "office  affinity  efficient  fluff  ffi  fi  fl     café  cafe\u{301}     Å  A\u{30a}     ậ  a\u{323}\u{302}",
    ),
    ("und-Zsye", "🚆   🌅   🧑🏽‍💻   👩‍👩‍👧‍👦   🏳️‍🌈   🇯🇵   👍🏽   1️⃣   ♥︎   ♥️"),
];

// No hard breaks or synthetic spaces between words in the Southeast Asian samples.
const PARAGRAPHS: &[(&str, &str)] = &[
    (
        "zh-Hans",
        "车窗外是连绵的山和河流。列车驶进隧道时，玻璃上映出一排暖色的灯光。再见到阳光时，我们已经到了下一站。",
    ),
    (
        "en",
        "Through the window we watched the river disappear into the hills. By the time the train left the tunnel, the next station was in sight.",
    ),
    (
        "th",
        "เมื่อรถไฟเคลื่อนออกจากสถานีผู้โดยสารมองเห็นแม่น้ำที่ไหลผ่านภูเขาและหมู่บ้านเล็กๆอยู่ไกลออกไป",
    ),
    (
        "lo",
        "ເມື່ອລົດໄຟອອກຈາກສະຖານີຜູ້ໂດຍສານສາມາດເຫັນແມ່ນ້ຳແລະພູເຂົາທີ່ຢູ່ໄກອອກໄປ",
    ),
    (
        "my",
        "မနက်ခင်းမှာရထားဘူတာကထွက်လာတဲ့အခါခရီးသည်တွေကပြတင်းပေါက်ကနေမြစ်နဲ့တောင်တန်းတွေကိုမြင်နိုင်ပါတယ်။",
    ),
    (
        "km",
        "នៅពេលរថភ្លើងចាកចេញពីស្ថានីយអ្នកដំណើរអាចមើលឃើញទន្លេនិងភ្នំព្រមទាំងភូមិតូចៗនៅឆ្ងាយតាមបង្អួច។",
    ),
];

const WIDTH: u32 = 1200;
const SECTION: u32 = 80 + 44 * ROWS.len() as u32;
const HEIGHT: u32 = SECTION + 60 + 152 * PARAGRAPHS.len().div_ceil(2) as u32;
const FRAMES: usize = 100;

fn at(x: u32, y: u32, width: u32, height: u32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x as f32),
            top: length(y as f32),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(width as f32),
            height: length(height as f32),
        },
        ..Default::default()
    }
}

fn sample(text: &str, wrap: bool, revision: usize) -> Visual {
    let text = if revision == 0 {
        text.to_owned()
    } else {
        format!("{text}  ·  {revision:03}")
    };
    Visual::Text(text, if wrap { 20. } else { 23. }, 400, Ink::Rgb(0x14253b))
}

struct Page {
    scene: Scene,
    labels: Vec<Handle>,
}

fn samples() -> impl Iterator<Item = (usize, &'static str, &'static str, bool)> {
    ROWS.iter()
        .chain(PARAGRAPHS)
        .enumerate()
        .map(|(i, &(tag, text))| (i, tag, text, i >= ROWS.len()))
}

impl Page {
    fn new(revisions: &[usize]) -> Self {
        let mut scene = Scene::new(WIDTH, HEIGHT, 1.).unwrap();
        let root = scene.root();
        let mut labels = Vec::new();
        for (y, title) in [(0, "Language and script"), (SECTION, "Paragraph wrapping")] {
            scene
                .append(
                    root,
                    at(0, y, WIDTH, 56),
                    Visual::Panel(Ink::Rgb(0x18334c), 0.),
                )
                .unwrap();
            scene
                .append(
                    root,
                    at(32, y + 11, WIDTH - 64, 40),
                    Visual::Text(title.into(), 24., 600, Ink::Rgb(0xffffff)),
                )
                .unwrap();
        }
        for (i, tag, text, wrap) in samples() {
            let (x, y, style) = if wrap {
                let index = (i - ROWS.len()) as u32;
                let x = 32 + 584 * (index % 2);
                let y = SECTION + 72 + 152 * (index / 2);
                (x, y, at(x, y + 26, 544, 120))
            } else {
                let y = 68 + 44 * i as u32;
                (32, y + 4, at(172, y, WIDTH - 204, 44))
            };
            scene
                .append(
                    root,
                    at(x, y, 136, 26),
                    Visual::Text(tag.into(), 16., 600, Ink::Rgb(0x146c79)),
                )
                .unwrap();
            let h = scene
                .append(
                    root,
                    style,
                    sample(text, wrap, revisions.get(i).copied().unwrap_or(0)),
                )
                .unwrap();
            scene.set_text_language(h, Some(tag)).unwrap();
            if matches!(tag, "ar" | "he") {
                scene
                    .set_paragraph_direction(h, Some(taffy::Direction::Rtl))
                    .unwrap();
            }
            if wrap {
                scene
                    .set_text_style(
                        h,
                        TextStyle {
                            wrap: true,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                scene
                    .set_paragraph_style(h, ParagraphStyle::default())
                    .unwrap();
            }
            labels.push(h);
        }
        Self { scene, labels }
    }

    fn update(&mut self, count: usize, revision: usize) {
        let changes = samples()
            .take(count)
            .map(|(i, _, text, wrap)| Change::Visual(self.labels[i], sample(text, wrap, revision)))
            .collect();
        self.scene.apply(changes).unwrap();
        self.scene.render().unwrap();
    }

    fn timings(&mut self, count: usize, start: usize) -> Vec<u128> {
        (start..start + FRAMES)
            .map(|n| {
                let t = Instant::now();
                self.update(count, n);
                t.elapsed().as_micros()
            })
            .collect()
    }

    fn capture(&mut self, out: &Path) {
        fs::create_dir_all(out).unwrap();
        self.scene.save(out.join("page.png")).unwrap();
        let mut metrics = String::from(
            "index\tlanguage\twrap\tx\ty\tbox_width\tbox_height\tbaseline\twidth\theight\ttext\n",
        );
        for (i, tag, text, wrap) in samples() {
            let h = self.labels[i];
            let [x, y, w, hgt] = self.scene.layout_bounds(h).unwrap().unwrap();
            let m = self.scene.text_metrics(h, wrap.then_some(w)).unwrap();
            writeln!(
                metrics,
                "{i}\t{tag}\t{wrap}\t{x}\t{y}\t{w}\t{hgt}\t{}\t{}\t{}\t{text}",
                m.baseline, m.width, m.height
            )
            .unwrap();
        }
        fs::write(out.join("metrics.tsv"), metrics).unwrap();
        let mut revisions = vec![0; self.labels.len()];
        for (name, n, revision) in [("local", 1, 1), ("all", self.labels.len(), 2)] {
            self.update(n, revision);
            self.scene.save(out.join(format!("{name}.png"))).unwrap();
            revisions[..n].fill(revision);
            let mut reference = Page::new(&revisions);
            reference.scene.render().unwrap();
            let mut different = 0;
            let mut peak = 0;
            for (&a, &b) in self.scene.pixels().iter().zip(reference.scene.pixels()) {
                if a != b {
                    different += 1;
                    for (a, b) in a.to_le_bytes().into_iter().zip(b.to_le_bytes()) {
                        peak = peak.max(a.abs_diff(b));
                    }
                }
            }
            if different > 0 {
                reference
                    .scene
                    .save(out.join(format!("{name}-reference.png")))
                    .unwrap();
            }
            println!("{name} different_pixels={different} peak_channel={peak}");
        }
    }
}

fn main() {
    let start = Instant::now();
    let mut page = Page::new(&[]);
    let render = Instant::now();
    page.scene.render().unwrap();
    let ready = Instant::now();
    let first = (ready - start).as_micros();
    let draw = (ready - render).as_micros();
    let arg = std::env::args().nth(1);
    if let Some(out) = arg.as_deref().and_then(|s| s.strip_prefix("--out=")) {
        page.capture(Path::new(out));
        return;
    }
    assert!(
        matches!(arg.as_deref(), None | Some("--bench")),
        "expected --bench or --out=DIR"
    );
    let n = page.labels.len();
    let local = page.timings(1, 1);
    let all = page.timings(n, FRAMES + 1);
    println!(
        r#"{{"main_to_first_frame_us":{first},"first_render_us":{draw},"labels":{n},"local_us":{local:?},"all_us":{all:?}}}"#
    );
}
