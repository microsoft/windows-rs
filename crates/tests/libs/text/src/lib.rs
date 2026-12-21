//! Tests for windows-text. DirectWrite needs no graphics device, so these run headless.

#[cfg(test)]
mod tests {
    use windows_text::*;

    fn layout(text: &str) -> TextLayout {
        let format = TextFormat::new("Segoe UI", 24.0);
        TextLayout::new(text, &format, 400.0, 200.0)
    }

    #[test]
    fn text_layout_metrics() {
        let layout = layout("Hello, Canvas!");
        assert_eq!(layout.text(), "Hello, Canvas!");

        let m = layout.metrics();
        assert_eq!(m.line_count, 1);
        assert!(m.width > 0.0);
        assert!(m.height > 0.0);
        assert!(m.width_including_trailing_whitespace >= m.width);
        assert_eq!(m.layout_width, 400.0);
        assert_eq!(m.layout_height, 200.0);
        assert_eq!(m.bounds().width(), m.width);
        assert_eq!(m.bounds().height(), m.height);
    }

    #[test]
    fn drawing_effect_scopes_do_not_overlap() {
        let layout = layout("Hello");
        let effect: windows_core::IUnknown = layout.to_interface().unwrap();
        let nested = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            layout.with_drawing_effects(&[(0..1, &effect)], || {
                layout.with_drawing_effects(&[], || {});
            });
        }));
        assert!(nested.is_err());
        // The outer call ended as the panic unwound, so another can run.
        layout.with_drawing_effects(&[(0..1, &effect)], || {});
    }

    #[test]
    fn bold_is_wider_than_normal() {
        let normal = TextFormat::new("Segoe UI", 24.0);
        let bold = TextFormat::new("Segoe UI", 24.0).with_weight(FontWeight::BOLD);
        let light = TextFormat::new("Segoe UI", 24.0).with_weight(FontWeight::LIGHT);
        let width = |f| TextLayout::new("Weight", f, 400.0, 200.0).metrics().width;
        assert!(width(&bold) > width(&normal));
        assert!(width(&normal) > width(&light));
    }

    #[test]
    fn alignment_moves_text() {
        let leading = TextFormat::new("Segoe UI", 24.0);
        let centered = TextFormat::new("Segoe UI", 24.0)
            .with_alignment(TextAlignment::Center)
            .with_paragraph_alignment(ParagraphAlignment::Trailing);
        let leading = TextLayout::new("Hi", &leading, 400.0, 200.0);
        let centered = TextLayout::new("Hi", &centered, 400.0, 200.0);
        assert_eq!(leading.metrics().left, 0.0);
        assert!(centered.metrics().left > 100.0);
        assert!(centered.metrics().top > 100.0);
    }

    #[test]
    fn format_clones_are_independent() {
        let left = |format: &TextFormat| TextLayout::new("Hi", format, 400.0, 200.0).metrics().left;

        for materialize in [false, true] {
            let base = TextFormat::new("Segoe UI", 24.0);
            if materialize {
                assert_eq!(left(&base), 0.0);
            }
            let centered = base.clone().with_alignment(TextAlignment::Center);
            if materialize {
                assert!(left(&centered) > 100.0);
            }
            let trailing = centered.clone().with_alignment(TextAlignment::Trailing);
            assert_eq!(left(&base), 0.0);
            assert!(left(&centered) > 100.0);
            assert!(left(&trailing) > left(&centered));

            // A layout keeps the settings its format had when the layout was created.
            let layout = TextLayout::new("Hi", &base, 400.0, 200.0);
            let changed = base.with_alignment(TextAlignment::Trailing);
            assert!(left(&changed) > 100.0);
            assert_eq!(layout.metrics().left, 0.0);
        }
    }

    #[test]
    fn invalid_format_settings_panic() {
        fn base() -> TextFormat {
            TextFormat::new("Segoe UI", 24.0)
        }
        let settings: [fn() -> TextFormat; 9] = [
            || TextFormat::new("Segoe UI", 0.0),
            || TextFormat::new("Segoe UI", f32::NAN),
            || base().with_weight(FontWeight(0)),
            || base().with_weight(FontWeight(1000)),
            || base().with_tab_width(0.0),
            || base().with_line_spacing(LineSpacing::Proportional(-1.0)),
            || base().with_line_spacing(LineSpacing::Proportional(f32::NAN)),
            || {
                base().with_line_spacing(LineSpacing::Uniform {
                    height: -1.0,
                    baseline: 0.0,
                })
            },
            || {
                base().with_line_spacing(LineSpacing::Uniform {
                    height: 10.0,
                    baseline: f32::NAN,
                })
            },
        ];
        for setting in settings {
            assert!(std::panic::catch_unwind(setting).is_err());
        }

        // DirectWrite validates the locale when the format is first used.
        let format = base().with_locale("en us");
        assert!(std::panic::catch_unwind(|| TextLayout::new("Hi", &format, 400.0, 200.0)).is_err());
    }

    #[test]
    fn text_layout_wraps_when_narrow() {
        let format = TextFormat::new("Segoe UI", 24.0).with_word_wrapping(WordWrapping::Wrap);

        let mut wide = TextLayout::new("word word word word word", &format, 1000.0, 500.0);
        assert_eq!(wide.metrics().line_count, 1);

        let narrow = TextLayout::new("word word word word word", &format, 60.0, 500.0);
        assert!(narrow.metrics().line_count > 1);

        wide.set_max_size(60.0, 500.0);
        assert!(wide.metrics().line_count > 1);
    }

    #[test]
    fn text_layout_no_wrap_stays_one_line() {
        let format = TextFormat::new("Segoe UI", 24.0).with_word_wrapping(WordWrapping::NoWrap);
        let layout = TextLayout::new("word word word word word", &format, 40.0, 500.0);
        assert_eq!(layout.metrics().line_count, 1);
    }

    #[test]
    fn hit_test_point_and_caret() {
        let layout = layout("Hello");

        let first = layout.hit_test_point(Vector2::new(0.0, 5.0));
        assert_eq!(first.text_range, 0..1);
        assert!(first.bounds.width() > 0.0);

        let past = layout.hit_test_point(Vector2::new(1000.0, 1000.0));
        assert!(!past.is_inside);
        assert!(past.is_trailing_hit);
        assert_eq!(past.text_range.end, 5);
        assert_eq!(past.caret_position(), 5);
        assert_eq!(first.caret_position(), 0);

        let caret0 = layout.caret_bounds(0, false);
        let caret3 = layout.caret_bounds(3, false);
        assert!(caret3.left > caret0.left);
        assert_eq!(caret0.width(), 0.0);
        assert!(caret0.height() > 0.0);

        let caret0_trailing = layout.caret_bounds(0, true);
        assert!(caret0_trailing.left > caret0.left);
        assert_eq!(caret0_trailing.left, layout.caret_bounds(1, false).left);
    }

    #[test]
    fn positions_are_utf8_offsets() {
        // 'a' is 1 byte, 'e' with acute is 2 bytes, the euro sign is 3 bytes, the emoji is 4 bytes
        // (a UTF-16 surrogate pair), and 'b' is 1 byte.
        let text = "a\u{e9}\u{20ac}\u{1f600}b";
        let layout = layout(text);

        let carets: Vec<f32> = [0, 1, 3, 6, 10, 11]
            .into_iter()
            .map(|i| layout.caret_bounds(i, false).left)
            .collect();
        assert!(carets.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(
            layout.caret_bounds(6, true).left,
            layout.caret_bounds(10, false).left
        );

        for (start, ch) in text.char_indices() {
            let caret = layout.caret_bounds(start, false);
            let hit = layout.hit_test_point(Vector2::new(caret.left + 1.0, caret.top + 1.0));
            assert_eq!(hit.text_range, start..start + ch.len_utf8());
            assert!(!hit.is_trailing_hit);
        }
    }

    #[test]
    #[should_panic]
    fn caret_bounds_rejects_non_boundary() {
        layout("\u{e9}").caret_bounds(1, false);
    }
    fn segoe() -> FontFace {
        FontCollection::system()
            .find("Segoe UI", FontWeight::NORMAL, FontStyle::Normal)
            .unwrap()
    }

    #[test]
    fn system_collection_finds_faces() {
        let system = FontCollection::system();
        let names = system.family_names();
        assert!(names.iter().any(|name| name == "Segoe UI"));
        assert_eq!(
            system
                .find("No Such Family", FontWeight::NORMAL, FontStyle::Normal)
                .unwrap_err(),
            windows_core::Error::empty()
        );

        let bold = system
            .find("segoe ui", FontWeight::BOLD, FontStyle::Italic)
            .unwrap();
        assert_eq!(bold.family_name(), "Segoe UI");
        assert_eq!(bold.weight(), FontWeight::BOLD);
        assert_eq!(bold.style(), FontStyle::Italic);
        assert!(!bold.is_color_font());

        // DirectWrite reuses face objects, so a face can key a cache.
        assert_eq!(segoe(), segoe());
        assert_ne!(segoe(), bold);
        assert!(
            system
                .find("Segoe UI Emoji", FontWeight::NORMAL, FontStyle::Normal)
                .unwrap()
                .is_color_font()
        );
    }

    #[test]
    fn font_and_glyph_metrics() {
        let face = segoe();
        let metrics = face.metrics();
        assert_eq!(metrics.design_units_per_em, 2048);
        assert!(metrics.ascent > metrics.cap_height);
        assert!(metrics.cap_height > metrics.x_height);
        assert!(metrics.glyph_box_bottom < 0);

        let w = face.glyph_index('W').unwrap();
        let i = face.glyph_index('i').unwrap();
        assert!(face.glyph_metrics(w).advance_width > face.glyph_metrics(i).advance_width);
        assert_eq!(
            face.glyph_metrics_many(&[w, i, w]),
            [
                face.glyph_metrics(w),
                face.glyph_metrics(i),
                face.glyph_metrics(w)
            ]
        );
        assert!(face.glyph_metrics_many(&[]).is_empty());
        assert_eq!(face.glyph_index('\u{10ffff}'), None);
    }

    #[test]
    fn collection_from_data() {
        let data = std::fs::read(std::env::var("WINDIR").unwrap() + r"\Fonts\consola.ttf").unwrap();
        let collection = FontCollection::from_data([data.as_slice()]).unwrap();
        assert_eq!(collection.family_names(), ["Consolas"]);
        assert!(
            collection
                .find("Segoe UI", FontWeight::NORMAL, FontStyle::Normal)
                .is_err()
        );

        // A format that uses the collection lays out with its font: Consolas is monospaced.
        let format = TextFormat::new("Consolas", 24.0).with_collection(&collection);
        let width = |text| TextLayout::new(text, &format, 400.0, 200.0).metrics().width;
        assert_eq!(width("iiii"), width("WWWW"));

        // A collection without Consolas cannot supply it, so the text is no longer monospaced.
        let data = std::fs::read(std::env::var("WINDIR").unwrap() + r"\Fonts\segoeui.ttf").unwrap();
        let collection = FontCollection::from_data([data.as_slice()]).unwrap();
        let format = format.with_collection(&collection);
        let width = |text| TextLayout::new(text, &format, 400.0, 200.0).metrics().width;
        assert!(width("iiii") < width("WWWW") / 2.0);

        assert!(FontCollection::from_data([b"not a font".as_slice()]).is_err());
    }

    fn font_data(file: &str) -> Vec<u8> {
        std::fs::read(std::env::var("WINDIR").unwrap() + r"\Fonts\" + file).unwrap()
    }

    #[test]
    fn collection_with_data_adds_fonts() {
        let consolas = FontCollection::from_data([font_data("consola.ttf").as_slice()]).unwrap();
        let both = consolas
            .with_data([font_data("segoeui.ttf").as_slice()])
            .unwrap();

        assert_eq!(consolas.family_names(), ["Consolas"]);
        let mut names = both.family_names();
        names.sort();
        assert_eq!(names, ["Consolas", "Segoe UI"]);
        assert!(
            both.find("Consolas", FontWeight::NORMAL, FontStyle::Normal)
                .is_ok()
        );

        assert!(consolas.with_data([b"not a font".as_slice()]).is_err());
    }

    #[test]
    fn collection_finds_typographic_family_names() {
        // The optical size axis splits Segoe UI Variable into families such as
        // "Segoe UI Variable Text", so no family has the typographic name.
        let variable = FontCollection::from_data([font_data("SegUIVar.ttf").as_slice()]).unwrap();
        let names = variable.family_names();
        assert!(names.iter().any(|name| name == "Segoe UI Variable Text"));
        assert_eq!(
            names
                .iter()
                .filter(|name| *name == "Segoe UI Variable")
                .count(),
            1
        );

        for weight in [FontWeight::NORMAL, FontWeight::BOLD] {
            let face = variable
                .find("segoe ui variable", weight, FontStyle::Normal)
                .unwrap();
            assert!(face.family_name().starts_with("Segoe UI Variable "));
            assert_eq!(face.weight(), weight);
        }

        // Every listed name is found.
        for name in names {
            assert!(
                variable
                    .find(&name, FontWeight::NORMAL, FontStyle::Normal)
                    .is_ok(),
                "{name}"
            );
        }
    }

    #[test]
    fn monospaced_faces() {
        assert!(face("Consolas").is_monospaced());
        assert!(!segoe().is_monospaced());
    }

    #[test]
    fn format_style_and_locale() {
        let width = |format: &TextFormat| {
            TextLayout::new("Slanted text", format, 400.0, 200.0)
                .metrics()
                .width
        };
        let normal = TextFormat::new("Segoe UI", 24.0);
        let italic = normal.clone().with_style(FontStyle::Italic);
        assert_ne!(width(&normal), width(&italic));

        // Changing a setting fixed at creation keeps the other settings.
        let centered = normal
            .with_alignment(TextAlignment::Center)
            .with_locale("en-gb")
            .with_style(FontStyle::Italic);
        let layout = TextLayout::new("Hi", &centered, 400.0, 200.0);
        assert!(layout.metrics().left > 100.0);
    }

    #[test]
    fn fallback_finds_typographic_family_names() {
        let system = FontCollection::system();
        let variable = system
            .find("Segoe UI Variable", FontWeight::NORMAL, FontStyle::Normal)
            .unwrap();
        let glyph = variable.glyph_index('W').unwrap();
        let advance = variable.glyph_metrics(glyph).advance_width as f32 * 100.0
            / variable.metrics().design_units_per_em as f32;

        let fallback = FontFallback::new(&system, &["Segoe UI Variable"]);
        let format = TextFormat::new("No Such Family", 100.0).with_fallback(&fallback);
        let width = TextLayout::new("W", &format, 1000.0, 1000.0)
            .metrics()
            .width;
        assert!((width - advance).abs() < 0.01, "{width} {advance}");
    }

    #[test]
    fn fallback_selects_preferred_family() {
        const SNOWMAN: char = '\u{2603}';
        let system = FontCollection::system();
        let face = |family| {
            system
                .find(family, FontWeight::NORMAL, FontStyle::Normal)
                .unwrap()
        };
        assert_eq!(face("Consolas").glyph_index(SNOWMAN), None);

        let width = |fallback: Option<&FontFallback>| {
            let mut format = TextFormat::new("Consolas", 100.0);
            if let Some(fallback) = fallback {
                format = format.with_fallback(fallback);
            }
            TextLayout::new(&SNOWMAN.to_string(), &format, 1000.0, 1000.0)
                .metrics()
                .width
        };
        let advance = |family| {
            let face = face(family);
            let glyph = face.glyph_index(SNOWMAN).unwrap();
            face.glyph_metrics(glyph).advance_width as f32 * 100.0
                / face.metrics().design_units_per_em as f32
        };

        // The character takes the advance of the first listed family that has it.
        for families in [
            ["No Such Family", "Segoe UI Symbol", "Segoe UI Emoji"],
            ["No Such Family", "Segoe UI Emoji", "Segoe UI Symbol"],
        ] {
            let fallback = FontFallback::new(&system, &families);
            assert!(
                (width(Some(&fallback)) - advance(families[1])).abs() < 0.01,
                "{families:?}"
            );
        }
        assert_ne!(advance("Segoe UI Symbol"), advance("Segoe UI Emoji"));

        // Families without the character leave it to the system fallback.
        let fallback = FontFallback::new(&system, &["Consolas"]);
        assert_eq!(width(Some(&fallback)), width(None));

        // Families missing from the collection are found among the system fonts, after earlier
        // families from the collection that lack the character.
        let consolas = FontCollection::from_data([font_data("consola.ttf").as_slice()]).unwrap();
        let fallback = FontFallback::new(&consolas, &["Consolas", "Segoe UI Symbol"]);
        assert!((width(Some(&fallback)) - advance("Segoe UI Symbol")).abs() < 0.01);
    }

    fn ranges(clusters: &[ClusterMetrics]) -> Vec<(usize, usize)> {
        clusters
            .iter()
            .map(|c| (c.text_range.start, c.text_range.end))
            .collect()
    }

    #[test]
    fn range_formatting() {
        let mut text = layout("ab");
        let height = text.metrics().height;
        text.set_font_size(1..2, 48.0);
        assert!(text.metrics().height > height);

        let mut text = layout("iiiiWWWW");
        let widths = |text: &TextLayout| {
            let clusters = text.cluster_metrics();
            (clusters[0].width, clusters[7].width)
        };
        let (narrow, wide) = widths(&text);
        assert!(narrow < wide);
        text.set_font_family(.., "Consolas");
        let (narrow, wide) = widths(&text);
        assert_eq!(narrow, wide);

        let mut text = layout("Hello");
        let width = text.metrics().width;
        text.set_font_weight(.., FontWeight::BLACK);
        assert!(text.metrics().width > width);

        let mut text = layout("Slanted text");
        let width = text.metrics().width;
        text.set_font_style(.., FontStyle::Italic);
        assert_ne!(text.metrics().width, width);

        // Consolas is missing from a Segoe UI collection until the range uses the system fonts.
        let data = std::fs::read(std::env::var("WINDIR").unwrap() + r"\Fonts\segoeui.ttf").unwrap();
        let segoe = FontCollection::from_data([data.as_slice()]).unwrap();
        let format = TextFormat::new("Consolas", 24.0).with_collection(&segoe);
        let mut text = TextLayout::new("iiiiWWWW", &format, 400.0, 200.0);
        let (narrow, wide) = widths(&text);
        assert!(narrow < wide);
        text.set_font_collection(.., &FontCollection::system());
        let (narrow, wide) = widths(&text);
        assert_eq!(narrow, wide);
    }

    #[test]
    fn font_features() {
        let format = TextFormat::new("Calibri", 24.0);
        let mut layout = TextLayout::new("fi", &format, 400.0, 200.0);
        assert_eq!(ranges(&layout.cluster_metrics()), [(0, 2)]);

        layout.set_font_features(.., &[FontFeature::new(b"liga", 0)]);
        assert_eq!(ranges(&layout.cluster_metrics()), [(0, 1), (1, 2)]);

        // The features replace the defaults, so ligatures need `liga` in the list.
        layout.set_font_features(.., &[FontFeature::new(b"kern", 1)]);
        assert_eq!(ranges(&layout.cluster_metrics()), [(0, 1), (1, 2)]);
        layout.set_font_features(.., &[FontFeature::new(b"liga", 1)]);
        assert_eq!(ranges(&layout.cluster_metrics()), [(0, 2)]);

        layout.set_font_features(.., &[FontFeature::new(b"kern", 1)]);
        layout.set_font_features(.., &[]);
        assert_eq!(ranges(&layout.cluster_metrics()), [(0, 2)]);
    }

    #[test]
    #[should_panic]
    fn range_must_be_on_char_boundaries() {
        layout("\u{e9}").set_underline(0..1, true);
    }

    #[test]
    fn line_metrics() {
        let lines = layout("one\r\ntwo \n\u{e9}\u{1f600}").line_metrics();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text_range, 0..5);
        assert_eq!(lines[0].newline_length, 2);
        assert_eq!(lines[0].trailing_whitespace_length, 2);
        assert_eq!(lines[1].text_range, 5..10);
        assert_eq!(lines[1].newline_length, 1);
        assert_eq!(lines[1].trailing_whitespace_length, 2);
        assert_eq!(lines[2].text_range, 10..16);
        assert_eq!(lines[2].newline_length, 0);
        assert!(
            lines
                .iter()
                .all(|line| line.bounds.height() > 0.0 && line.baseline > 0.0)
        );

        let format = TextFormat::new("Segoe UI", 24.0);
        let wrapped = TextLayout::new("aaaa bbbb", &format, 70.0, 200.0);
        let lines = wrapped.line_metrics();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text_range, 0..5);
        assert_eq!(lines[0].trailing_whitespace_length, 1);
        assert_eq!(lines[1].text_range, 5..9);

        let bounds = wrapped.range_bounds(..);
        assert_eq!(bounds.len(), 2);
        assert!(bounds[0].top < bounds[1].top);
        assert_eq!(wrapped.range_bounds(1..3).len(), 1);

        // Far down a layout, every line keeps its own height, though its bounds round.
        let small = TextFormat::new("Segoe UI", 14.0);
        let many = TextLayout::new(&"a ".repeat(6_000), &small, 8.0, f32::MAX).line_metrics();
        assert!(many.len() > 5_000);
        assert!(many.iter().all(|line| line.height == many[0].height));
        assert!(many.iter().any(|line| line.bounds.height() != line.height));

        // Lines stack from the top of the text, which moves when the paragraph is centered.
        let format = format.with_paragraph_alignment(ParagraphAlignment::Center);
        let mut centered = TextLayout::new("aaaa bbbb cccc", &format, 120.0, 400.0);
        centered.set_font_size(5..9, 48.0);
        let metrics = centered.metrics();
        let lines = centered.line_metrics();
        assert_eq!(lines.len(), 3);
        assert!(metrics.top > 0.0);
        assert_eq!(lines[0].bounds.top, metrics.top);
        for line in &lines {
            let caret = centered.caret_bounds(line.text_range.start, false);
            assert!((caret.top - line.bounds.top).abs() < 0.01);
        }
        assert!(lines[1].bounds.height() > lines[0].bounds.height());
    }

    #[test]
    fn cluster_metrics() {
        let clusters = layout("a e\u{301}\u{1f600}\n").cluster_metrics();
        assert_eq!(ranges(&clusters), [(0, 1), (1, 2), (2, 5), (5, 9), (9, 10)]);
        assert!(clusters[1].is_whitespace && clusters[1].can_wrap_line_after);
        assert!(clusters[4].is_newline);
        assert!(!clusters[0].is_whitespace && !clusters[0].is_right_to_left);

        assert!(layout("\u{5d0}").cluster_metrics()[0].is_right_to_left);
        assert!(layout("").cluster_metrics().is_empty());
    }

    #[test]
    fn long_text_offsets() {
        // Characters of every UTF-8 length, so that chunks of the offset index split them.
        let text = "a\u{e9}\u{20ac}\u{1f600}".repeat(100);
        let format = TextFormat::new("Segoe UI", 24.0);
        let layout = TextLayout::new(&text, &format, 1e6, 200.0);

        let clusters = layout.cluster_metrics();
        let expected: Vec<_> = text
            .char_indices()
            .map(|(index, ch)| (index, index + ch.len_utf8()))
            .collect();
        assert_eq!(ranges(&clusters), expected);

        let mut left = 0.0;
        for cluster in &clusters {
            let start = cluster.text_range.start;
            let caret = layout.caret_bounds(start, false);
            assert!((caret.left - left).abs() < 0.01);

            let hit = layout.hit_test_point(Vector2::new(left + cluster.width / 2.0, 10.0));
            assert_eq!(hit.text_range, cluster.text_range);
            left += cluster.width;
        }

        // Wrapped lines and their glyph runs start beyond the first chunk.
        let wrapped = TextLayout::new(&text, &format, 300.0, 1e6);
        let lines = wrapped.line_metrics();
        assert!(lines.len() > 1);
        let mut end = 0;
        for line in &lines {
            assert_eq!(line.text_range.start, end);
            end = line.text_range.end;
        }
        assert_eq!(end, text.len());

        let runs = wrapped.glyph_runs();
        assert!(runs.len() > 1);
        for run in &runs {
            assert!(text.is_char_boundary(run.text_range.start));
            assert!(text.is_char_boundary(run.text_range.end));
            for glyph in &run.glyphs {
                assert!(run.text_range.contains(&glyph.text_position));
                assert!(
                    expected
                        .iter()
                        .any(|&(start, _)| start == glyph.text_position)
                );
            }
        }
        let mut covered: Vec<_> = runs.iter().map(|run| run.text_range.clone()).collect();
        covered.sort_by_key(|range| range.start);
        assert_eq!(covered.first().unwrap().start, 0);
        assert_eq!(covered.last().unwrap().end, text.len());
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn glyph_runs_place_glyphs_at_carets() {
        let layout = layout("Hello, world");
        let runs = layout.glyph_runs();
        assert_eq!(runs.len(), 1);

        let run = &runs[0];
        assert_eq!(run.font_face.family_name(), "Segoe UI");
        assert_eq!(run.font_size, 24.0);
        assert!(!run.is_right_to_left);
        assert_eq!(run.text_range, 0..12);
        assert_eq!(run.baseline_origin.x, 0.0);
        assert!(close(
            run.baseline_origin.y,
            layout.line_metrics()[0].baseline
        ));
        assert_eq!(run.glyphs.len(), 12);

        let face = &run.font_face;
        for (index, (glyph, ch)) in run.glyphs.iter().zip(layout.text().chars()).enumerate() {
            assert_eq!(glyph.text_position, index);
            assert_eq!(Some(glyph.id), face.glyph_index(ch));
            assert_eq!(glyph.position.y, run.baseline_origin.y);
            assert!(close(
                glyph.position.x,
                layout.caret_bounds(index, false).left
            ));
        }

        let last = run.glyphs.last().unwrap();
        assert!(close(
            last.position.x + last.advance,
            layout.metrics().width
        ));
    }

    #[test]
    fn glyph_runs_map_clusters_to_utf8() {
        // A combining accent joins its letter's cluster, and the emoji falls back to another
        // face in its own run.
        let layout = layout("e\u{301}x\u{1F600}");
        let runs = layout.glyph_runs();
        assert!(runs.len() >= 2);
        assert_eq!(runs[0].text_range, 0..4);
        assert_eq!(runs.last().unwrap().text_range, 4..8);
        assert_ne!(runs[0].font_face, runs.last().unwrap().font_face);

        let positions: Vec<_> = runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.text_position))
            .collect();
        assert_eq!(positions.first(), Some(&0));
        assert!(
            positions
                .iter()
                .all(|position| [0, 3, 4].contains(position))
        );
        assert!(positions.contains(&3));
        assert_eq!(positions.last(), Some(&4));
    }

    #[test]
    fn glyph_runs_keep_tabs_without_glyphs() {
        let layout = layout("a\t\tb");
        let runs = layout.glyph_runs();
        let tabs = runs.iter().find(|run| run.text_range == (1..3)).unwrap();
        assert!(tabs.glyphs.is_empty());
        assert_eq!(runs.last().unwrap().text_range, 3..4);
    }

    #[test]
    fn glyph_runs_right_to_left() {
        let layout = layout("\u{5E9}\u{5DC}\u{5D5}\u{5DD}");
        let runs = layout.glyph_runs();
        assert_eq!(runs.len(), 1);

        let run = &runs[0];
        assert!(run.is_right_to_left);
        assert_eq!(run.text_range, 0..8);

        // The first glyph in text order is the rightmost, ending at the run's origin.
        let first = &run.glyphs[0];
        assert!(close(
            first.position.x + first.advance,
            run.baseline_origin.x
        ));

        for pair in run.glyphs.windows(2) {
            assert!(close(
                pair[1].position.x + pair[1].advance,
                pair[0].position.x
            ));
        }

        for glyph in &run.glyphs {
            let caret = layout.caret_bounds(glyph.text_position, false);
            assert!(close(glyph.position.x + glyph.advance, caret.left));
        }
    }

    #[test]
    fn decorations() {
        let mut layout = layout("Hello world");
        assert!(layout.decorations().is_empty());

        layout.set_underline(0..5, true);
        layout.set_strikethrough(6.., true);
        let decorations = layout.decorations();
        assert_eq!(decorations.len(), 2);

        let baseline = layout.line_metrics()[0].baseline;
        let underline = decorations
            .iter()
            .find(|d| d.kind == DecorationKind::Underline)
            .unwrap();
        let strikethrough = decorations
            .iter()
            .find(|d| d.kind == DecorationKind::Strikethrough)
            .unwrap();

        let hello = layout.range_bounds(0..5)[0];
        assert!(close(underline.bounds.left, hello.left));
        assert!(close(underline.bounds.right, hello.right));
        assert!(underline.bounds.top > baseline);
        assert!(underline.bounds.height() > 0.0);

        let world = layout.range_bounds(6..)[0];
        assert!(close(strikethrough.bounds.left, world.left));
        assert!(close(strikethrough.bounds.right, world.right));
        assert!(strikethrough.bounds.bottom < baseline);
        assert!(strikethrough.bounds.height() > 0.0);
    }

    #[test]
    fn decorations_right_to_left() {
        let mut layout = layout("abc \u{5E9}\u{5DC}\u{5D5}\u{5DD}");
        layout.set_underline(4.., true);
        let decorations = layout.decorations();
        assert_eq!(decorations.len(), 1);

        let hebrew = layout.range_bounds(4..)[0];
        assert!(close(decorations[0].bounds.left, hebrew.left));
        assert!(close(decorations[0].bounds.right, hebrew.right));
    }

    fn face(family: &str) -> FontFace {
        FontCollection::system()
            .find(family, FontWeight::NORMAL, FontStyle::Normal)
            .unwrap()
    }

    #[test]
    fn rasterize_glyph() {
        let face = face("Segoe UI");
        let glyph = face.glyph_index('H').unwrap();
        let image = face.rasterize(glyph, 32.0, Vector2::zero()).unwrap();
        assert_eq!(image.data.len(), (image.width * image.height) as usize);

        // The ink sits on the baseline and rises about a cap height above it.
        let metrics = face.metrics();
        let cap_height =
            32.0 * f32::from(metrics.cap_height) / f32::from(metrics.design_units_per_em);
        assert!((image.top as f32 + cap_height).abs() <= 1.0);
        assert!((image.top + image.height as i32).abs() <= 1);
        assert!(image.left >= 0);

        // The stems are fully covered and the edges are antialiased.
        assert!(image.data.contains(&255));
        assert!(image.data.iter().any(|&a| a > 0 && a < 255));

        let large = face.rasterize(glyph, 64.0, Vector2::zero()).unwrap();
        assert!(large.height.abs_diff(image.height * 2) <= 2);
    }

    #[test]
    fn rasterize_subpixel_offset() {
        let face = face("Segoe UI");
        let glyph = face.glyph_index('l').unwrap();
        let whole = face.rasterize(glyph, 16.0, Vector2::zero()).unwrap();
        let half = face.rasterize(glyph, 16.0, Vector2::new(0.5, 0.0)).unwrap();
        assert_ne!(whole.data, half.data);

        let shifted = face.rasterize(glyph, 16.0, Vector2::new(3.0, 2.0)).unwrap();
        assert_eq!(shifted.left, whole.left + 3);
        assert_eq!(shifted.top, whole.top + 2);
        assert_eq!(shifted.data, whole.data);
    }

    #[test]
    fn rasterize_small_glyph_is_not_antialiased_vertically() {
        let face = face("Segoe UI");
        let glyph = face.glyph_index('E').unwrap();
        let whole = face.rasterize(glyph, 11.0, Vector2::zero()).unwrap();
        let half = face.rasterize(glyph, 11.0, Vector2::new(0.0, 0.5)).unwrap();
        assert_eq!(half.top, whole.top + 1);
        assert_eq!(half.data, whole.data);
    }

    #[test]
    fn rasterize_space_is_empty() {
        let face = face("Segoe UI");
        let glyph = face.glyph_index(' ').unwrap();
        assert_eq!(face.rasterize(glyph, 32.0, Vector2::zero()), None);
        assert_eq!(face.rasterize_cleartype(glyph, 32.0, Vector2::zero()), None);
    }

    #[test]
    fn rasterize_cleartype() {
        let face = face("Segoe UI");
        let glyph = face.glyph_index('H').unwrap();
        let gray = face.rasterize(glyph, 16.0, Vector2::zero()).unwrap();
        let image = face
            .rasterize_cleartype(glyph, 16.0, Vector2::zero())
            .unwrap();
        assert_eq!(image.data.len(), (image.width * image.height * 3) as usize);
        assert!(image.left.abs_diff(gray.left) <= 1 && image.top.abs_diff(gray.top) <= 1);
        assert!(image.width.abs_diff(gray.width) <= 2 && image.height.abs_diff(gray.height) <= 1);

        // The stripes of an edge pixel are covered unequally.
        assert!(image.data.chunks(3).any(|rgb| rgb[0] != rgb[2]));

        let half = face
            .rasterize_cleartype(glyph, 16.0, Vector2::new(0.5, 0.0))
            .unwrap();
        assert_ne!(image.data, half.data);
    }

    #[test]
    fn raster_bounds_match_images() {
        let bounds = |image: GlyphImage| (image.left, image.top, image.width, image.height);
        let expected = |bounds: GlyphBounds| (bounds.left, bounds.top, bounds.width, bounds.height);

        for family in ["Segoe UI", "Consolas"] {
            let face = face(family);
            for ch in ['H', 'g', 'j', '.', ' '] {
                let glyph = face.glyph_index(ch).unwrap();
                // Large sizes take DirectWrite's outline rendering mode.
                for size in [9.0, 16.0, 31.5, 300.0] {
                    for offset in [
                        Vector2::zero(),
                        Vector2::new(0.25, 0.5),
                        Vector2::new(3.0, 2.0),
                    ] {
                        assert_eq!(
                            face.raster_bounds(glyph, size, offset).map(expected),
                            face.rasterize(glyph, size, offset).map(bounds),
                            "{family} {ch:?} {size} {offset:?}"
                        );
                        assert_eq!(
                            face.raster_bounds_cleartype(glyph, size, offset)
                                .map(expected),
                            face.rasterize_cleartype(glyph, size, offset).map(bounds),
                            "{family} {ch:?} {size} {offset:?} cleartype"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn color_layers() {
        let text = face("Segoe UI");
        assert_eq!(text.color_layers(text.glyph_index('A').unwrap()), None);

        let emoji = face("Segoe UI Emoji");
        let glyph = emoji.glyph_index('\u{1F600}').unwrap();
        let layers = emoji.color_layers(glyph).unwrap();
        assert!(layers.len() > 1);
        assert!(layers.iter().all(|layer| layer.glyph != glyph));
        assert!(layers.iter().any(|layer| layer.color.is_some()));

        for layer in &layers {
            if let Some(color) = layer.color {
                assert!(color.iter().all(|c| (0.0..=1.0).contains(c)));
            }
        }

        let base = emoji.rasterize(glyph, 32.0, Vector2::zero()).unwrap();
        let painted = layers
            .iter()
            .filter_map(|layer| emoji.rasterize(layer.glyph, 32.0, Vector2::zero()))
            .collect::<Vec<_>>();
        assert!(!painted.is_empty());

        // Every layer lies within the base glyph's outline.
        for image in &painted {
            assert!(image.left >= base.left - 1 && image.top >= base.top - 1);
            assert!(image.left + image.width as i32 <= base.left + base.width as i32 + 1);
            assert!(image.top + image.height as i32 <= base.top + base.height as i32 + 1);
        }
    }

    #[test]
    fn rendering_params() {
        let params = RenderingParams::system();
        assert!(params.gamma > 0.0);
        assert!(params.grayscale_enhanced_contrast >= 0.0);
        assert!(params.enhanced_contrast >= 0.0);
        assert!((0.0..=1.0).contains(&params.cleartype_level));
        assert_eq!(params, RenderingParams::system());
    }

    #[test]
    fn gamma_ratios() {
        let mut params = RenderingParams::system();

        params.gamma = 1.8;
        let expected = [0.148_054_42, -0.894_594_55, 1.475_908, -0.324_668_26];
        for (ratio, expected) in params.gamma_ratios().into_iter().zip(expected) {
            assert!((ratio - expected).abs() < 1e-6, "{ratio} != {expected}");
        }

        params.gamma = 1.0;
        assert_eq!(params.gamma_ratios(), [0.0; 4]);

        // Values outside 1.0 to 2.2 use the nearest supported gamma.
        params.gamma = 0.5;
        assert_eq!(params.gamma_ratios(), [0.0; 4]);
        let highest = {
            params.gamma = 2.2;
            params.gamma_ratios()
        };
        params.gamma = 3.0;
        assert_eq!(params.gamma_ratios(), highest);
    }

    #[test]
    fn shared_across_threads() {
        let data = std::fs::read(std::env::var("WINDIR").unwrap() + r"\Fonts\consola.ttf").unwrap();
        let loaded = FontCollection::from_data([data.as_slice()]).unwrap();
        let system = FontCollection::system();
        let fallback = FontFallback::new(&system, &["Segoe UI Symbol"]);
        let format = TextFormat::new("Consolas", 24.0)
            .with_collection(&loaded)
            .with_fallback(&fallback);
        let face = loaded
            .find("Consolas", FontWeight::NORMAL, FontStyle::Normal)
            .unwrap();

        let work = |face: &FontFace| {
            let glyph = face.glyph_index('W').unwrap();
            let layout = TextLayout::new("\u{2603} snow", &format, 400.0, 200.0);
            (
                face.metrics(),
                face.glyph_metrics(glyph),
                layout.metrics(),
                system
                    .find("Segoe UI", FontWeight::BOLD, FontStyle::Normal)
                    .unwrap()
                    .weight(),
            )
        };
        let expected = work(&face);

        // Use the same objects from several threads at once.
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    barrier.wait();
                    for _ in 0..50 {
                        assert_eq!(work(&face), expected);
                    }
                });
            }
        });

        // A layout can move to another thread.
        let layout = TextLayout::new("snow", &format, 400.0, 200.0);
        let width = std::thread::spawn(move || layout.metrics().width)
            .join()
            .unwrap();
        assert!(width > 0.0);
    }

    #[test]
    fn justified_fills_wrapped_lines() {
        let text = "word word word word word word word word";
        let width = |alignment| {
            let format = TextFormat::new("Segoe UI", 24.0).with_alignment(alignment);
            TextLayout::new(text, &format, 200.0, 400.0).metrics().width
        };
        assert_eq!(width(TextAlignment::Justified), 200.0);
        assert!(width(TextAlignment::Leading) < 190.0);
    }

    #[test]
    fn reading_direction() {
        let format =
            TextFormat::new("Segoe UI", 24.0).with_writing_mode(WritingMode::HorizontalRightToLeft);
        let layout = TextLayout::new("Hi", &format, 400.0, 100.0);

        // The leading edge is on the right, so the text aligns there.
        let metrics = layout.metrics();
        assert!(close(metrics.left + metrics.width, 400.0));
        assert_eq!(layout.caret_bounds(0, false).left, metrics.left);
    }

    #[test]
    fn trimming_ends_with_ellipsis() {
        let text = "The quick brown fox jumps over the lazy dog";
        let format = TextFormat::new("Segoe UI", 24.0).with_word_wrapping(WordWrapping::NoWrap);
        assert!(TextLayout::new(text, &format, 150.0, 100.0).metrics().width > 150.0);

        let format = format.with_trimming(Trimming::Word);
        let layout = TextLayout::new(text, &format, 150.0, 100.0);
        assert!(layout.metrics().width <= 150.0);

        // The visible words, then the ellipsis with an empty range where they end.
        let runs = layout.glyph_runs();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].text_range, 0..9);
        assert_eq!(runs[1].text_range, 9..9);
        assert_eq!(runs[1].font_face, segoe());
        let ellipsis = runs[1].glyphs[0];
        assert_eq!(Some(ellipsis.id), segoe().glyph_index('\u{2026}'));
        assert_eq!(ellipsis.text_position, 9);
        assert!(ellipsis.position.x >= runs[0].glyphs[8].position.x);

        // Text that fits is not trimmed.
        let layout = TextLayout::new("The quick", &format, 150.0, 100.0);
        assert_eq!(layout.glyph_runs().len(), 1);

        // Trimming applies to the last line that fits in the height.
        let format = TextFormat::new("Segoe UI", 24.0).with_trimming(Trimming::Character);
        let layout = TextLayout::new(text, &format, 150.0, 40.0);
        let runs = layout.glyph_runs();
        assert!(runs.last().unwrap().text_range.is_empty());
    }

    #[test]
    fn line_spacing() {
        let lines = |spacing| {
            let format = TextFormat::new("Segoe UI", 20.0).with_line_spacing(spacing);
            TextLayout::new("one\ntwo\nthree", &format, 400.0, 400.0).line_metrics()
        };

        let default = lines(LineSpacing::Default);
        assert_eq!(lines(LineSpacing::Proportional(1.0)), default);

        // Proportional spacing splits the extra space evenly above and below the text.
        let double = lines(LineSpacing::Proportional(2.0));
        let (height, baseline) = (default[0].bounds.height(), default[0].baseline);
        for (index, line) in double.iter().enumerate() {
            assert!(close(line.bounds.height(), 2.0 * height));
            assert!(close(line.baseline, baseline + height / 2.0));
            assert!(close(line.bounds.top, index as f32 * 2.0 * height));
        }

        let uniform = lines(LineSpacing::Uniform {
            height: 40.0,
            baseline: 30.0,
        });
        for (index, line) in uniform.iter().enumerate() {
            assert_eq!(
                (line.bounds.top, line.bounds.height(), line.baseline),
                (index as f32 * 40.0, 40.0, 30.0)
            );
        }
    }

    #[test]
    fn tab_width() {
        let tab = |format: TextFormat| {
            TextLayout::new("a\tb", &format, 400.0, 100.0)
                .caret_bounds(2, false)
                .left
        };
        assert_eq!(tab(TextFormat::new("Segoe UI", 24.0)), 96.0);
        assert_eq!(
            tab(TextFormat::new("Segoe UI", 24.0).with_tab_width(100.0)),
            100.0
        );
    }

    #[test]
    fn range_locale() {
        // Cambria has a Serbian form of the Cyrillic be.
        let format = TextFormat::new("Cambria", 24.0);
        let mut layout = TextLayout::new("\u{431} \u{431}", &format, 400.0, 100.0);
        layout.set_locale(3.., "sr-Cyrl-RS");
        let ids: Vec<u16> = layout
            .glyph_runs()
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.id))
            .collect();
        assert_eq!(ids.len(), 3);
        assert_ne!(ids[0], ids[2]);
    }
}
