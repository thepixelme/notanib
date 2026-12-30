//! The colours in use: paper and ink, worked out from a theme file and made
//! safe to read. The files themselves are in themes.rs.

use gpui::{App, Global, Hsla, Rgba, rgb};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub paper: Hsla,
    /// The list of notes, and blocks of code.
    pub list: Hsla,
    /// Behind the tabs of the list: a shade deeper than the list itself.
    pub head: Hsla,
    /// The note that is open.
    pub row: Hsla,
    /// Whatever is under the pointer.
    pub hover: Hsla,
    pub ink: Hsla,
    pub heading: Hsla,
    /// Text that supports: other notes, code, quotes.
    pub soft: Hsla,
    /// Markdown marks and hints.
    pub faint: Hsla,
    pub accent: Hsla,
    pub inks: Inks,
    pub selection: Hsla,
    /// A selection in a window that isn't in front.
    pub selection_idle: Hsla,
    /// The ribbon of a note in Bookmarks.
    pub ribbon: Hsla,
    /// A thin line that only parts one thing from another.
    pub line: Hsla,
    pub scrollbar: Hsla,
    pub notice: Hsla,
    /// Words that aren't in their file. No theme can set these two.
    pub alarm: Hsla,
    pub on_alarm: Hsla,
    /// Drawn around what a tint alone tells apart, when the system asks for more
    /// contrast.
    pub edge: Option<Hsla>,
}

/// What tells the parts of a note apart where its Markdown shows, by colour
/// alone. Headings and list markers have the accent, and marks are faint. No
/// theme file has to know these: they are old inks, mixed with the theme's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inks {
    pub strong: Hsla,
    pub emphasis: Hsla,
    pub code: Hsla,
    pub link: Hsla,
}

/// Ochre, plum, moss and blue, as places on the wheel, and how strong each is.
/// Ochre is the strongest, or it would pass for the brown of the marks.
const INKS: [(f32, f32); 4] = [
    (34. / 360., 0.9),
    (300. / 360., 0.4),
    (140. / 360., 0.45),
    (212. / 360., 0.5),
];
/// Nearer the accent than this, an ink moves on around the wheel.
const APART: f32 = 28. / 360.;

impl Inks {
    fn each(self, change: impl Fn(Hsla) -> Hsla) -> Self {
        Self {
            strong: change(self.strong),
            emphasis: change(self.emphasis),
            code: change(self.code),
            link: change(self.link),
        }
    }
}

impl Global for Theme {}

/// The colours a theme file can hold, for one appearance.
#[derive(Clone, Copy, Default)]
pub struct Colors {
    pub paper: Rgba,
    pub ink: Rgba,
    pub accent: Rgba,
    pub list: Option<Rgba>,
    pub row: Option<Rgba>,
    pub heading: Option<Rgba>,
    pub soft: Option<Rgba>,
    pub faint: Option<Rgba>,
    pub selection: Option<Rgba>,
    pub ribbon: Option<Rgba>,
    pub line: Option<Rgba>,
}

/// The least contrast for text, from WCAG 2.
const READABLE: f32 = 4.5;
/// The same when the system asks for more, from WCAG 2's stricter level.
const CLEAR: f32 = 7.;
/// The least for a line that has a meaning.
const VISIBLE: f32 = 3.;
/// How strongly a line without one is drawn.
const LINE: f32 = 0.2;

impl Theme {
    /// Fills in what the file leaves out, then moves any colour that can't be
    /// read. Also says which of the file's own colours had to move.
    pub fn new(c: &Colors) -> (Self, Vec<&'static str>) {
        let (black, white) = (rgb(0x000000), rgb(0xffffff));
        // The end of the scale that text on this paper heads for. Black or
        // white is always above 4.5, whatever the paper.
        let dark = contrast(white, c.paper) > contrast(black, c.paper);
        let (far, near) = if dark { (white, black) } else { (black, white) };
        // What the file leaves out is worked out from colours that do show.
        let shown = |color| nudge(color, far, |color| contrast(color, c.paper) >= READABLE);
        let (own_ink, own_accent) = (shown(c.ink), shown(c.accent));
        let mut moved = Vec::new();

        // A ground is good when the darkest or lightest ink shows on it.
        let mut ground = |name, given: Option<Rgba>, own: Rgba, behind: Option<Rgba>| {
            let fit = |color| nudge(color, c.paper, |color| contrast(far, color) >= READABLE);
            let mut color = fit(given.unwrap_or(own));
            if let Some(behind) = behind.filter(|behind| same(color, *behind)) {
                // Paper of a middling grey has room on one side only.
                color = [own, mix(behind, near, 0.12), mix(behind, far, 0.12)]
                    .map(fit)
                    .into_iter()
                    .find(|color| !same(*color, behind))
                    .unwrap_or(color);
            }
            if given.is_some_and(|given| given != color) {
                moved.push(name);
            }
            color
        };
        let list = ground("list", c.list, mix(c.paper, own_ink, 0.04), None);
        let row = mix(list, own_ink, if dark { 0.1 } else { 0.07 });
        let row = ground("row", c.row, row, Some(list));
        let head = if dark { mix(list, black, 0.5) } else { row };
        let head = ground("head", None, head, Some(list));
        let hover = ground("hover", None, mix(list, row, 0.5), None);
        let notice = ground("notice", None, mix(c.paper, own_ink, 0.06), None);
        let selection = mix(c.paper, own_accent, if dark { 0.26 } else { 0.16 });
        let selection = ground("selection", c.selection, selection, Some(c.paper));
        let soft = c.soft.unwrap_or(mix(own_ink, c.paper, 0.22));
        let idle = mix(c.paper, soft, if dark { 0.13 } else { 0.1 });
        let idle = ground("selection", None, idle, None);

        let mut text = |name, given: Option<Rgba>, own: Rgba, grounds: &[Rgba]| {
            let color = nudge(given.unwrap_or(own), far, |color| {
                grounds.iter().all(|g| contrast(color, *g) >= READABLE)
            });
            if given.is_some_and(|given| given != color) {
                moved.push(name);
            }
            color
        };
        let page = [c.paper, selection, idle];
        let quiet = [c.paper, list, selection, idle];
        let all = [c.paper, list, head, row, hover, notice, selection, idle];
        let ink = text("ink", Some(c.ink), c.ink, &all);
        let heading = text("heading", c.heading, ink, &page);
        let soft = text("soft", c.soft, soft, &all);
        let faint = text("faint", c.faint, mix(ink, c.paper, 0.32), &quiet);
        let accent = text("accent", Some(c.accent), c.accent, &all);

        let hue = Hsla::from(accent).h;
        let colorless = Hsla::from(accent).s < 0.1;
        let [strong, emphasis, code, link] = INKS.map(|(h, s)| {
            let gap = (h - hue + 1.5).rem_euclid(1.) - 0.5;
            let h = if gap.abs() < APART && !colorless {
                (hue + APART.copysign(gap)).rem_euclid(1.)
            } else {
                h
            };
            let l = if dark { 0.68 } else { 0.32 };
            let color = mix(gpui::hsla(h, s, l, 1.).into(), ink, 0.1);
            Hsla::from(text("inks", None, color, &page))
        });

        // A ribbon says something, so it has to show on the paper.
        let ribbon = nudge(c.ribbon.unwrap_or(accent), far, |color| {
            contrast(color, c.paper) >= VISIBLE
        });
        if c.ribbon.is_some_and(|given| given != ribbon) {
            moved.push("ribbon");
        }

        // Burnt orange or amber, whichever stands out more from this paper.
        let alarm = [(rgb(0xa63c06), white), (rgb(0xf2a65a), rgb(0x1c1410))]
            .into_iter()
            .max_by(|a, b| contrast(a.0, c.paper).total_cmp(&contrast(b.0, c.paper)))
            .unwrap_or((black, white));

        let theme = Self {
            paper: c.paper.into(),
            list: list.into(),
            head: head.into(),
            row: row.into(),
            hover: hover.into(),
            ink: ink.into(),
            heading: heading.into(),
            soft: soft.into(),
            faint: faint.into(),
            accent: accent.into(),
            inks: Inks {
                strong,
                emphasis,
                code,
                link,
            },
            selection: selection.into(),
            selection_idle: idle.into(),
            ribbon: ribbon.into(),
            line: Hsla::from(c.line.unwrap_or(soft)).opacity(LINE),
            scrollbar: Hsla::from(soft).opacity(0.3),
            notice: notice.into(),
            alarm: alarm.0.into(),
            on_alarm: alarm.1.into(),
            edge: None,
        };
        (theme, moved)
    }

    /// The same theme for a system set to increase contrast: clearer text, and
    /// lines around what only a tint told apart.
    pub fn clearer(self) -> Self {
        let paper: Rgba = self.paper.into();
        let (black, white) = (rgb(0x000000), rgb(0xffffff));
        let far = [black, white]
            .into_iter()
            .max_by(|a, b| contrast(*a, paper).total_cmp(&contrast(*b, paper)))
            .unwrap_or(black);
        // Paper of a middling grey can't have 7 on it. It gets all there is.
        let goal = CLEAR.min(contrast(far, paper) - 0.01);
        let ground = |color: Hsla| nudge(color.into(), paper, |color| contrast(far, color) >= goal);
        let [list, head, row, hover, notice, selection, idle] = [
            self.list,
            self.head,
            self.row,
            self.hover,
            self.notice,
            self.selection,
            self.selection_idle,
        ]
        .map(ground);
        let all = [paper, list, head, row, hover, notice, selection, idle];
        let against = |color: Hsla, least: f32| -> Hsla {
            nudge(color.into(), far, |color| {
                all.iter().all(|ground| contrast(color, *ground) >= least)
            })
            .into()
        };
        let edge = against(self.row, VISIBLE);
        let on_alarm: Rgba = self.on_alarm.into();
        let away = if contrast(on_alarm, white) > contrast(on_alarm, black) {
            white
        } else {
            black
        };
        let alarm = nudge(self.alarm.into(), away, |color| {
            contrast(color, on_alarm) >= CLEAR
        });
        Self {
            paper: self.paper,
            list: list.into(),
            head: head.into(),
            row: row.into(),
            hover: hover.into(),
            notice: notice.into(),
            selection: selection.into(),
            selection_idle: idle.into(),
            ink: against(self.ink, goal),
            heading: against(self.heading, goal),
            soft: against(self.soft, goal),
            faint: against(self.faint, goal),
            accent: against(self.accent, goal),
            inks: self.inks.each(|ink| against(ink, goal)),
            ribbon: against(self.ribbon, VISIBLE),
            line: edge,
            scrollbar: edge,
            alarm: alarm.into(),
            on_alarm: self.on_alarm,
            edge: Some(edge),
        }
    }

    /// The same theme for what sits on an alarm: its words and its buttons.
    pub fn on_alarm(self) -> Self {
        Self {
            ink: self.on_alarm,
            accent: self.on_alarm,
            hover: self.on_alarm.opacity(0.1),
            ..self
        }
    }

    /// On the way from this theme to another.
    pub fn toward(self, to: Self, part: f32) -> Self {
        let on_its_way = |a: Hsla, b: Hsla| blend(a, b, part);
        Self {
            paper: on_its_way(self.paper, to.paper),
            list: on_its_way(self.list, to.list),
            head: on_its_way(self.head, to.head),
            row: on_its_way(self.row, to.row),
            hover: on_its_way(self.hover, to.hover),
            ink: on_its_way(self.ink, to.ink),
            heading: on_its_way(self.heading, to.heading),
            soft: on_its_way(self.soft, to.soft),
            faint: on_its_way(self.faint, to.faint),
            accent: on_its_way(self.accent, to.accent),
            inks: Inks {
                strong: on_its_way(self.inks.strong, to.inks.strong),
                emphasis: on_its_way(self.inks.emphasis, to.inks.emphasis),
                code: on_its_way(self.inks.code, to.inks.code),
                link: on_its_way(self.inks.link, to.inks.link),
            },
            selection: on_its_way(self.selection, to.selection),
            selection_idle: on_its_way(self.selection_idle, to.selection_idle),
            ribbon: on_its_way(self.ribbon, to.ribbon),
            line: on_its_way(self.line, to.line),
            scrollbar: on_its_way(self.scrollbar, to.scrollbar),
            notice: on_its_way(self.notice, to.notice),
            alarm: on_its_way(self.alarm, to.alarm),
            on_alarm: on_its_way(self.on_alarm, to.on_alarm),
            edge: match (self.edge, to.edge) {
                (Some(a), Some(b)) => Some(on_its_way(a, b)),
                (_, edge) => edge,
            },
        }
    }

    /// A button that is filled, and the word on it.
    pub fn button(self) -> (Hsla, Hsla) {
        const CLEAR_WORD: f32 = 5.;
        let (white, black) = (gpui::white().into(), gpui::black().into());
        let color: Rgba = self.ribbon.into();
        // A colour that is far too light for white has a dark word.
        let word = if contrast(color, white) >= VISIBLE {
            white
        } else {
            black
        };
        let away = if word == white { black } else { white };
        let color = nudge(color, away, |color| contrast(color, word) >= CLEAR_WORD);
        (color.into(), word.into())
    }

    pub fn get(cx: &App) -> Self {
        *cx.global::<Self>()
    }
}

/// Between two colours, by what the screen mixes and not by their names: from
/// red to blue there is no green.
pub fn blend(a: Hsla, b: Hsla, part: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let alpha = a.a + (b.a - a.a) * part;
    let color = mix(a, b, part);
    Rgba { a: alpha, ..color }.into()
}

/// Goes towards `end` only as far as it must. `end` itself is always good.
fn nudge(color: Rgba, end: Rgba, good: impl Fn(Rgba) -> bool) -> Rgba {
    (0..20)
        .map(|step| mix(color, end, step as f32 / 20.))
        .find(|color| good(*color))
        .unwrap_or(end)
}

fn mix(a: Rgba, b: Rgba, share: f32) -> Rgba {
    let part = |a: f32, b: f32| a + (b - a) * share;
    Rgba {
        r: part(a.r, b.r),
        g: part(a.g, b.g),
        b: part(a.b, b.b),
        a: 1.,
    }
}

/// Too close to tell apart.
fn same(a: Rgba, b: Rgba) -> bool {
    apart(a, b) < 0.03
}

fn apart(a: Rgba, b: Rgba) -> f32 {
    let parts = [a.r - b.r, a.g - b.g, a.b - b.b];
    parts.into_iter().map(f32::abs).fold(0., f32::max)
}

/// WCAG 2's contrast ratio, from 1 to 21.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let luminance = |c: Rgba| {
        let channel = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Every pair of text and ground the window draws.
    pub fn assert_readable(t: &Theme, what: &str) {
        let page = [t.paper, t.selection, t.selection_idle];
        let quiet = [t.paper, t.list, t.selection, t.selection_idle];
        let all = [
            t.paper,
            t.list,
            t.head,
            t.row,
            t.hover,
            t.notice,
            t.selection,
            t.selection_idle,
        ];
        let pressed = mix(t.alarm.into(), t.on_alarm.into(), 0.1);
        let alarm = [t.alarm, pressed.into()];
        for (name, text, grounds) in [
            ("ink", t.ink, &all[..]),
            ("heading", t.heading, &page),
            ("soft", t.soft, &all),
            ("faint", t.faint, &quiet),
            ("accent", t.accent, &all),
            ("strong", t.inks.strong, &page),
            ("emphasis", t.inks.emphasis, &page),
            ("code", t.inks.code, &page),
            ("link", t.inks.link, &page),
            ("words on an alarm", t.on_alarm().ink, &alarm),
            ("button on an alarm", t.on_alarm().accent, &alarm),
        ] {
            for ground in grounds {
                let ratio = contrast(text.into(), (*ground).into());
                // A hair under, for the trip through hue and back.
                assert!(ratio >= READABLE - 0.01, "{what}: {name} is at {ratio}");
            }
        }
        // Clearer themes have edges for this.
        if t.edge.is_some() {
            return;
        }
        assert!(contrast(t.alarm.into(), t.paper.into()) > 1.75, "{what}");
        assert!(contrast(t.ribbon.into(), t.paper.into()) >= VISIBLE - 0.01);
        for (a, b) in [(t.selection, t.paper), (t.row, t.list), (t.head, t.list)] {
            assert!(apart(a.into(), b.into()) > 0.029, "{what}");
        }
    }

    /// What `clearer` promises, on any paper.
    pub fn assert_clear(t: &Theme, what: &str) {
        assert_readable(t, what);
        let paper: Rgba = t.paper.into();
        let most = contrast(rgb(0), paper).max(contrast(rgb(0xffffff), paper));
        let goal = CLEAR.min(most) - 0.05;
        for ground in [t.paper, t.list, t.row, t.selection, t.selection_idle] {
            let Inks {
                strong,
                emphasis,
                code,
                link,
            } = t.inks;
            for text in [
                t.ink, t.soft, t.accent, t.faint, strong, emphasis, code, link,
            ] {
                let ratio = contrast(text.into(), ground.into());
                assert!(ratio >= goal, "{what}: {ratio}, not {goal}");
            }
            let edge = contrast(t.edge.unwrap().into(), ground.into());
            assert!(edge >= VISIBLE - 0.01, "{what}: an edge is at {edge}");
        }
        assert!(contrast(t.on_alarm.into(), t.alarm.into()) >= CLEAR - 0.05);
    }

    pub fn ink_on_paper(t: &Theme) -> f32 {
        contrast(t.ink.into(), t.paper.into())
    }

    #[test]
    fn no_colours_can_hide_the_words_or_an_alarm() {
        // A small random number generator, so that a failure comes back.
        let mut seed = 7u32;
        let mut color = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            rgb(seed >> 8)
        };
        for _ in 0..20_000 {
            let c = Colors {
                paper: color(),
                ink: color(),
                accent: color(),
                list: Some(color()),
                row: Some(color()),
                heading: Some(color()),
                soft: Some(color()),
                faint: Some(color()),
                selection: Some(color()),
                ribbon: Some(color()),
                line: Some(color()),
            };
            let theme = Theme::new(&c).0;
            assert_readable(&theme, "random");
            assert_clear(&theme.clearer(), "random, clearer");
        }
        for paper in 0..=255 {
            let paper = rgb(paper * 0x010101);
            let c = Colors {
                paper,
                ink: paper,
                accent: paper,
                ..Colors::default()
            };
            let (theme, moved) = Theme::new(&c);
            assert_readable(&theme, "one colour for everything");
            assert_eq!(moved, ["ink", "accent"]);
        }
    }

    #[test]
    fn three_colours_are_enough() {
        let c = Colors {
            paper: rgb(0xffffff),
            ink: rgb(0x202020),
            accent: rgb(0x204080),
            ..Colors::default()
        };
        let (theme, moved) = Theme::new(&c);
        assert_readable(&theme, "three colours");
        assert!(moved.is_empty());
        assert_eq!(theme.ink, rgb(0x202020).into());
    }
}
