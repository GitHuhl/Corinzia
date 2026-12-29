//! Editing on the page: clicks, popovers, slurs, selection, parts, condensing, transposing, filters, lyrics.

use super::*;

#[test]
fn engraves_pages_and_panorama() {
    let a = app(View::Page);
    assert_eq!(a.score.pages.len(), 1);
    assert!(a.score.pages[0].height > a.score.pages[0].width, "A4 portrait");
    let b = app(View::Panorama);
    assert_eq!(b.score.pages.len(), 1);
    assert!(b.score.pages[0].width > b.score.pages[0].height * 3.0, "one long system");
}

#[test]
fn clefs_keys_and_barlines_change_by_right_click() {
    use corinzia_layout::font::Glyph;
    let mut a = app(View::Page);
    // A barline inside the first system (not its first bar's start).
    let left = a.score.pages[0].staves[0].left;
    let bar = *marks(&a, |i| matches!(i, Item::Line { from, to, .. } if (from.x - to.x).abs() < 1e-3 && (from.y - to.y).abs() >= 3.9 && from.x > left + 5.0)).first().unwrap();
    let before = a.editor.movement().unwrap().barlines.len();
    right_click(&mut a, bar);
    assert_eq!(a.score.popover.as_ref().unwrap().kind, PopoverKind::Barline);
    retype(&mut a, "||");
    assert_eq!(a.editor.movement().unwrap().barlines.len(), before + 1);

    // The first staff's clef: the clef at the start becomes bass.
    let clef = *marks(&a, |i| matches!(i, Item::Glyph { glyph, .. } if [Glyph::GClef, Glyph::FClef, Glyph::CClef].iter().any(|g| g.codepoint() == *glyph))).first().unwrap();
    right_click(&mut a, clef);
    assert_eq!(a.score.popover.as_ref().unwrap().kind, PopoverKind::Clef);
    retype(&mut a, "bass");
    let m = a.editor.movement().unwrap();
    assert!(m.lanes.iter().any(|l| l.clefs.iter().any(|c| c.clef == "bass" && c.at == Frac::ZERO)), "{:?}", m.lanes.iter().map(|l| &l.clefs).collect::<Vec<_>>());

    // A key signature's accidental: the key at the start changes.
    a.editor.clear_selection();
    a.editor.caret = Frac::ZERO;
    let _ = a.open_popover(PopoverKind::Key);
    retype(&mut a, "D");
    let sharp = *marks(&a, |i| matches!(i, Item::Glyph { glyph, .. } if *glyph == Glyph::Sharp.codepoint())).first().unwrap();
    right_click(&mut a, sharp);
    assert_eq!(a.score.popover.as_ref().unwrap().kind, PopoverKind::Key);
    retype(&mut a, "Eb");
    let m = a.editor.movement().unwrap();
    assert_eq!((m.keys.len(), m.keys[0].fifths), (1, -3));
}

#[test]
fn the_note_input_shadow_follows_the_pointer_by_itself() {
    // Nothing else redraws the window (no playback, no audition, no
    // autosave): moving the pointer alone must redraw the shadow.
    use iced::widget::canvas::Program;
    let mut a = app(View::Page);
    let _ = a.act(Action::SetInput(true));
    let view = a.score_view();
    let mut state = score_view::Interaction::default();
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 700.0));
    let px = a.score.zoom * score_view::BASE_PX;
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let st = &a.score.pages[0].staves[0];
    let screen = |dx: f32| iced::Point::new((origins[0].x + st.left + 8.0 + dx) * px + a.score.pan.x, (origins[0].y + st.top + 1.0) * px + a.score.pan.y);
    let moved = |p: iced::Point, state: &mut score_view::Interaction| {
        view.update(state, &iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: p }), bounds, iced::mouse::Cursor::Available(p)).is_some()
    };
    for k in 0..50 {
        assert!(moved(screen(k as f32 * 0.5), &mut state), "move {k} redraws the shadow");
    }
    assert!(!moved(screen(24.5), &mut state), "no move, no redraw");
}

#[test]
fn the_note_input_shadow_is_where_a_click_writes() {
    let mut a = app(View::Page);
    let _ = a.act(Action::SetInput(true));
    assert!(a.editor.input_mode);
    let g = score_view::Ghost { glyph: corinzia_layout::font::Glyph::NoteheadBlack.codepoint(), dots: 0, grid: 1.0 };
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    // Over the first staff, a little into its second bar, a space above the top line.
    let st = a.score.pages[0].staves[0].clone();
    let col = *a.score.pages[0].columns.iter().filter(|c| c.system == st.system && c.quarter >= 4.0).nth(1).unwrap();
    let desk = iced::Point::new(origins[0].x + col.x + 0.3, origins[0].y + st.top - 1.0);
    let (spot, ..) = score_view::ghost_spot(&a.score.pages, &origins, &a.pages_of(a.editor.movement), desk, g).expect("a shadow");
    let at = score_view::locate(&a.score.pages, &origins, desk);
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: None, at, shift: false }));
    a.sync();
    let id = a.editor.selection.expect("a note written");
    let head = a.score.pages.iter().zip(&origins).find_map(|(p, o)| p.items.iter().find_map(|i| match i {
        Item::Glyph { id: g, at, .. } if *g == id => Some(iced::Point::new(at.x + o.x, at.y + o.y)),
        _ => None,
    })).expect("engraved");
    // The note above the staff can push the staff down (its skyline now
    // reaches over the line); the shadow keeps its place on the staff.
    let moved = a.score.pages[0].staves[0].top - st.top;
    let spot = iced::Point::new(spot.x, spot.y + moved);
    assert!(head.distance(spot) < 0.05, "shadow {spot:?}, note {head:?}");
}

#[test]
fn popovers_open_by_the_caret() {
    let mut a = app(View::Page);
    a.editor.clear_selection();
    a.editor.caret = Frac::int(2);
    let _ = a.open_popover(PopoverKind::Tempo);
    let first = a.score.popover.as_ref().and_then(|p| p.anchor).expect("anchored");
    a.editor.caret = Frac::int(1);
    let _ = a.open_popover(PopoverKind::Tempo);
    let earlier = a.score.popover.as_ref().and_then(|p| p.anchor).unwrap();
    assert!(earlier.x < first.x || earlier.y < first.y, "{earlier:?} before {first:?}");
}

#[test]
fn words_on_the_page_are_double_clicked_and_retyped() {
    use corinzia_score::score::ids;
    let mut a = app(View::Page);
    let m = |a: &App| a.editor.project.movements[0].clone();
    // The title, the movement's title and the composer.
    click_item(&mut a, ids::PROJECT_TITLE, 2);
    assert_eq!(a.score.popover.as_ref().map(|p| (p.kind, p.input.clone())), Some((PopoverKind::Title, "Serenade (demo)".into())));
    retype(&mut a, "Nocturne");
    assert_eq!(a.editor.project.title, "Nocturne");
    click_item(&mut a, ids::MOVEMENT_TITLE, 2);
    retype(&mut a, "II. Lento");
    assert_eq!(m(&a).title, "II. Lento");
    click_item(&mut a, ids::COMPOSER, 2);
    retype(&mut a, "Anon.");
    assert_eq!(a.editor.project.composer, "Anon.");
    // The tempo mark.
    click_item(&mut a, ids::tempo(0), 2);
    assert_eq!(a.score.popover.as_ref().unwrap().input, "Andante 84");
    retype(&mut a, "Allegro 132");
    assert_eq!((m(&a).tempo[0].text.as_str(), m(&a).tempo[0].bpm), ("Allegro", 132.0));
    // Expression text.
    click_item(&mut a, 50, 2);
    assert_eq!(a.score.popover.as_ref().map(|p| p.kind), Some(PopoverKind::Expression));
    retype(&mut a, "espress.");
    assert_eq!(m(&a).lanes[0].texts[0].text, "espress.");
    // A dynamic: a click selects it, a double-click retypes it, and
    // Delete removes it.
    let first = m(&a).lanes[0].voices[0].events[0].clone();
    let d = ids::dynamic(first.id);
    click_item(&mut a, d, 1);
    assert_eq!(a.editor.selection, Some(d));
    assert!(a.score.selected.contains(&d), "drawn selected");
    assert!(a.editor.selection_label().starts_with("Dynamic mp"), "{}", a.editor.selection_label());
    click_item(&mut a, d, 2);
    retype(&mut a, "sfz");
    assert_eq!(m(&a).lanes[0].voices[0].events[0].dynamic, dynamic_index("sfz"));
    assert!(a.score.pages[0].items.iter().any(|it| matches!(it, Item::Glyph { glyph, id, .. } if *id == d && *glyph == corinzia_layout::font::Glyph::DynamicZ.codepoint())));
    a.editor.select(Some(d));
    let _ = a.act(Action::Delete);
    assert_eq!(m(&a).lanes[0].voices[0].events[0].dynamic, None);
    // Shift+D types one on the selected note.
    a.editor.select(Some(first.heads[0].id));
    let _ = a.act(Action::Popover(PopoverKind::Dynamic));
    retype(&mut a, "fp");
    assert_eq!(m(&a).lanes[0].voices[0].events[0].dynamic, dynamic_index("fp"));
    assert!(a.editor.apply_popover(PopoverKind::Dynamic, "loud").is_err());
    // Every change is one undo step.
    a.editor.undo();
    assert_eq!(m(&a).lanes[0].voices[0].events[0].dynamic, None);
}

#[test]
fn escape_and_blank_paper_deselect() {
    let mut a = app(View::Page);
    let slur = a.editor.project.movements[0].slurs[0].id;
    // A slur, then Escape.
    assert!(a.editor.select_slur(slur));
    let _ = a.act(Action::Escape);
    assert_eq!(a.editor.selected_slur(), None);
    a.sync();
    assert!(a.score.selected.is_empty());
    // A slur, then a click on the paper (no staff under it).
    assert!(a.editor.select_slur(slur));
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: None, at: None, shift: false }));
    assert_eq!(a.editor.selected_slur(), None);
    // A note, then a click on the paper just above the staff.
    let head = a.editor.project.movements[0].lanes[0].voices[0].events[0].heads[0].id;
    a.editor.select(Some(head));
    let above = score_view::StaffPoint { page: 0, part: 0, quarter: 0.5, step_below_top: -6 };
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: None, at: Some(above), shift: false }));
    assert!(a.editor.selection.is_none() && a.editor.range.is_none());
    // A dynamic, then Escape.
    let d = corinzia_score::score::ids::dynamic(a.editor.project.movements[0].lanes[0].voices[0].events[0].id);
    a.editor.select(Some(d));
    let _ = a.act(Action::Escape);
    assert!(a.editor.selection.is_none());
}

#[test]
fn slurs_are_selected_and_moved_to_other_notes_with_the_mouse() {
    let mut a = app(View::Page);
    let events = |a: &App| a.editor.project.movements[0].lanes[0].voices[0].events.clone();
    let notes = |a: &App| events(a).iter().filter(|e| !e.heads.is_empty()).cloned().collect::<Vec<_>>();
    // Only the flute's first two notes slurred.
    a.editor.project.movements[0].slurs.clear();
    let n = notes(&a);
    a.editor.select(Some(n[0].heads[0].id));
    let _ = a.act(Action::Slur);
    let slur = a.editor.project.movements[0].slurs[0].id;
    let slur_of = |a: &App| {
        let n = notes(a);
        let s = a.editor.project.movements[0].slurs.iter().find(|s| s.id == slur)?;
        Some((n.iter().position(|e| e.id == s.from)?, n.iter().position(|e| e.id == s.to)?))
    };
    assert_eq!(slur_of(&a), Some((0, 1)));
    a.editor.clear_selection();
    a.sync();
    // A click on its curve selects it (not its note), with a handle at each end.
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let handles = score_view::slur_handles(&a.score.pages, &origins, slur);
    assert_eq!(handles.len(), 2, "start and end handles");
    let curve = iced::Point::new((handles[0].1.x + handles[1].1.x) / 2.0, (handles[0].1.y + handles[1].1.y) / 2.0);
    let on_curve = (0..12).map(|k| iced::Point::new(curve.x, curve.y - 1.5 + 0.25 * k as f32)).find(|p| score_view::hit_test(&a.score.pages, &origins, *p) == Some(slur));
    assert!(on_curve.is_some(), "the curve is a hit target");
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(slur), at: None, shift: false }));
    assert_eq!(a.editor.selected_slur(), Some(slur));
    assert!(a.score.selected.contains(&slur), "drawn selected");
    // Dragging the end handle over to the fourth note: the end snaps from
    // note to note, and the whole drag is one undo step.
    let q = |e: &corinzia_model::Event| score_view::StaffPoint { page: 0, part: 0, quarter: quarters(e.start), step_below_top: 4 };
    for k in [2, 3] {
        let _ = a.update(Message::Canvas(ViewEvent::SlurDrag { handle: SlurHandle::End, at: q(&n[k]) }));
    }
    let _ = a.update(Message::Canvas(ViewEvent::SlurDragEnd));
    assert_eq!(slur_of(&a), Some((0, 3)));
    assert_eq!(a.editor.undo_label(), Some("Move slur"));
    a.editor.undo();
    assert_eq!(slur_of(&a), Some((0, 1)), "one drag, one undo step");
    a.editor.redo();
    // The start dragged onto the second note; the slur stays selected.
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(slur), at: None, shift: false }));
    let _ = a.update(Message::Canvas(ViewEvent::SlurDrag { handle: SlurHandle::Start, at: q(&n[1]) }));
    let _ = a.update(Message::Canvas(ViewEvent::SlurDragEnd));
    assert_eq!(slur_of(&a), Some((1, 3)));
    assert_eq!(a.editor.selected_slur(), Some(slur));
    // A start can't pass its end.
    let _ = a.update(Message::Canvas(ViewEvent::SlurDrag { handle: SlurHandle::Start, at: q(&n[6]) }));
    let _ = a.update(Message::Canvas(ViewEvent::SlurDragEnd));
    assert_eq!(slur_of(&a), Some((2, 3)));
    // Keys: Shift+→ lengthens it by a note, Alt+← moves its start back.
    let _ = a.act(Action::Extend(1));
    let _ = a.act(Action::Nudge(-1));
    assert_eq!(slur_of(&a), Some((1, 4)));
    // X flips it; Delete removes it and leaves the notes.
    let above = score_view::slur_above(&a.score.pages, slur).unwrap();
    let _ = a.act(Action::Flip);
    assert_eq!(score_view::slur_above(&a.score.pages, slur), Some(!above));
    let count = events(&a).len();
    let _ = a.act(Action::Delete);
    assert_eq!(slur_of(&a), None);
    assert_eq!(events(&a).len(), count);
    assert_eq!(a.editor.selected_slur(), None);
}

#[test]
fn clicking_a_notehead_selects_it() {
    let mut a = app(View::Page);
    let first = a.editor.project.movements[0].lanes[0].voices[0].events[0].heads[0].id; // E5 in the flute
    let at = head_on_screen(&a, first);
    let px = a.score.zoom * score_view::BASE_PX;
    let desk = iced::Point::new((at.x - a.score.pan.x) / px, (at.y - a.score.pan.y) / px);
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    assert_eq!(score_view::hit_test(&a.score.pages, &origins, desk), Some(first));
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(first), at: None, shift: false }));
    a.editor.status.clear();
    assert_eq!(a.editor.selection_label(), "E5 · Flute · bar 1");
    assert!(a.score.selected.contains(&first));
    // Empty paper selects nothing.
    assert_eq!(score_view::hit_test(&a.score.pages, &origins, iced::Point::new(2.0, 2.0)), None);
}

#[test]
fn zoom_keeps_the_point_under_the_cursor() {
    let mut a = app(View::Page);
    let id = a.editor.project.movements[0].lanes[1].voices[0].events[2].heads[0].id;
    let before = head_on_screen(&a, id);
    let z0 = a.score.zoom;
    let _ = a.update(Message::Canvas(ViewEvent::Zoom { factor: 1.6, around: before }));
    let after = head_on_screen(&a, id);
    assert!((after.x - before.x).abs() < 0.5 && (after.y - before.y).abs() < 0.5, "{before:?} -> {after:?}");
    assert!((a.score.zoom - z0 * 1.6).abs() < 1e-6);
}

#[test]
fn condensing_puts_two_flutes_on_one_staff() {
    let p = crate::editor::instruments::new_project("Duo", "Flute 1, Flute 2, Cello", 2).unwrap();
    let mut a = App::new(p, None, View::Page, String::new());
    // Bar 1 in unison, bar 2 apart; the cello rests.
    for (lane, notes) in [(0, [0, 1, 2, 3, 4, 4, 4, 4]), (1, [0, 1, 2, 3, 2, 2, 2, 2])] {
        a.editor.select(None);
        a.editor.set_input_mode(true);
        a.editor.caret_lane = lane;
        a.editor.caret = corinzia_score::Frac::ZERO;
        for s in notes {
            a.editor.enter_note(s, false);
        }
        a.editor.set_input_mode(false);
    }
    let mut l = a.editor.project.layout.clone();
    l.condense = true;
    let parts = a.editor.project.part_layout.clone();
    a.editor.set_layout(l, parts, Default::default());
    a.sync();
    assert_eq!(a.score.staff_lanes, [0, 2], "the flutes on staff 0, the cello on 1");
    let m = a.editor.movement().unwrap();
    let mut s = corinzia_model::notation::score(&a.editor.project, m);
    corinzia_model::notation::condense(&mut s);
    assert_eq!(s.parts[0].name, "Flute 1.2");
    assert!(s.parts[0].texts.iter().any(|t| t.text == "a 2" && t.at.is_zero()));
    let second = s.parts[0].voices.iter().find(|v| v.index == 2).unwrap();
    assert!(second.events.iter().all(|e| e.start >= corinzia_score::Frac::int(1)), "bar 1 written once");
    assert_eq!(second.events.iter().filter(|e| !e.pitches.is_empty()).count(), 4);
    // Parts are never condensed.
    let _ = a.update(Message::SetPart(Some(a.editor.project.players[1].id)));
    a.sync();
    assert_eq!(a.score.staff_lanes, [1]);
}

#[test]
fn a_part_shows_one_player_as_written_and_maps_staves_to_lanes() {
    let p = crate::editor::instruments::new_project("Trio", "Flute, Clarinet, Piano", 8).unwrap();
    let mut a = App::new(p, None, View::Page, String::new());
    a.sync();
    assert_eq!(a.score.staff_lanes, [0, 1, 2, 3]);
    let clarinet = a.editor.project.players[1].id;
    let piano = a.editor.project.players[2].id;
    let _ = a.update(Message::SetPart(Some(piano)));
    a.sync();
    // The piano's two staves, engraved as staves 0 and 1.
    assert_eq!(a.score.staff_lanes, [2, 3]);
    assert_eq!(a.score.pages[0].staves.iter().filter(|s| s.system == 0).count(), 2);
    // Eight empty bars: one multi-bar rest, counted 8.
    let eight = corinzia_layout::font::Glyph::TimeSigDigit(8).codepoint();
    assert!(a.score.pages[0].items.iter().any(|i| matches!(i, corinzia_layout::display::Item::Glyph { glyph, .. } if *glyph == eight)));
    // A click on the part's first staff enters into the piano's right hand.
    a.editor.set_input_mode(true);
    a.click(None, Some(StaffPoint { page: 0, part: 0, quarter: 0.0, step_below_top: 4 }), false);
    assert_eq!(a.editor.caret_lane, 2);
    assert!(!a.editor.project.movements[0].lanes[2].voices[0].events.iter().all(|e| e.is_rest()));
    // The clarinet's part is written a tone up: concert C is written D.
    let _ = a.update(Message::SetPart(Some(clarinet)));
    a.editor.caret_lane = 1;
    a.editor.caret = Frac::ZERO;
    a.editor.transposed = false;
    a.editor.enter_note(0, false);
    let score = corinzia_model::notation::part_score(&a.editor.project, &a.editor.project.movements[0], clarinet);
    assert_eq!(score.parts.len(), 1);
    assert!(score.instrument.starts_with("Clarinet") && score.instrument == score.parts[0].name);
    assert_eq!(score.parts[0].voices[0].events[0].pitches[0].step, 1, "written D");
    // Parts PDF: every player's part.
    let pages = files::parts_pages(&a.editor.project);
    assert!(pages.len() >= 3);
}

#[test]
fn typing_in_input_mode_re_engraves() {
    let mut a = App::new(crate::editor::instruments::blank("T", &[("Flute", "Fl.", "treble")], 2), None, View::Page, String::new());
    let before = a.score.engraved;
    for t in ["n", "4", "c", "d", "e", "shift+c"] {
        key(&mut a, t);
    }
    assert!(a.editor.input_mode);
    assert_ne!(a.score.engraved, before, "re-engraved after the edit");
    let ev = &a.editor.project.movements[0].lanes[0].voices[0].events;
    assert_eq!(ev.iter().filter(|e| !e.is_rest()).count(), 3);
    assert_eq!(ev[2].heads.len(), 2, "Shift+C added to the chord");
    key(&mut a, "ctrl+z");
    assert_eq!(a.editor.project.movements[0].lanes[0].voices[0].events[2].heads.len(), 1);
}

#[test]
fn clicking_a_staff_in_input_mode_enters_a_note() {
    let mut a = App::new(crate::editor::instruments::blank("T", &[("Flute", "Fl.", "treble")], 2), None, View::Page, String::new());
    key(&mut a, "n");
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let st = a.score.pages[0].staves[0].clone();
    // Second line from the top of a treble staff is D5; one beat in.
    let col = a.score.pages[0].columns.iter().find(|c| c.system == st.system && c.quarter == 0.0).unwrap();
    let x = col.x + 0.5;
    let at = score_view::locate(&a.score.pages, &origins, iced::Point::new(x, st.top + 1.0)).unwrap();
    assert_eq!((at.part, at.step_below_top), (0, 2));
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: None, at: Some(at), shift: false }));
    let ev = &a.editor.project.movements[0].lanes[0].voices[0].events;
    assert_eq!(editor::pitch_name(ev[0].heads[0].pitch), "D5");
}

#[test]
fn marquee_selects_a_passage_and_popovers_apply() {
    let mut a = app(View::Page);
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let ids = score_view::ids_in(&a.score.pages, &origins, iced::Point::new(0.0, 0.0), iced::Point::new(1000.0, 1000.0));
    let _ = a.update(Message::Canvas(ViewEvent::Marquee { ids, shift: false }));
    let r = a.editor.range.unwrap();
    assert_eq!((r.lane_from, r.lane_to), (0, 1));
    assert!(a.score.selected.len() > 20);
    let _ = a.update(Message::Act(Action::Popover(PopoverKind::Key)));
    assert!(a.score.popover.is_some());
    let _ = a.update(Message::Popover(PopoverMsg::Input("x".into())));
    let _ = a.update(Message::Popover(PopoverMsg::Submit));
    assert!(a.score.popover.as_ref().unwrap().error.is_some(), "bad input keeps the popover open with a hint");
    let _ = a.update(Message::Popover(PopoverMsg::Input("D".into())));
    let _ = a.update(Message::Popover(PopoverMsg::Submit));
    assert!(a.score.popover.is_none());
    assert_eq!(a.editor.project.movements[0].keys[0].fifths, 2);
    key(&mut a, "esc");
    assert!(a.editor.range.is_none());
}

#[test]
fn a_click_in_empty_bar_space_selects_the_bar() {
    let mut a = app(View::Page);
    a.sync();
    // Between notes of bar 2 on the cello's staff, on its middle line.
    a.click(None, Some(StaffPoint { page: 0, part: 1, quarter: 5.5, step_below_top: 4 }), false);
    let r = a.editor.range.expect("a bar selected");
    assert_eq!((r.lane_from, r.lane_to, r.from, r.to), (1, 1, Frac::int(1), Frac::int(2)));
    // Shift-click in bar 4 of the flute: bars 2-4 on both staves.
    a.click(None, Some(StaffPoint { page: 0, part: 0, quarter: 13.0, step_below_top: 2 }), true);
    let r = a.editor.range.unwrap();
    assert_eq!((r.lane_from, r.lane_to, r.from, r.to), (0, 1, Frac::int(1), Frac::int(4)));
    // Far from any staff: the selection clears.
    a.click(None, Some(StaffPoint { page: 0, part: 0, quarter: 13.0, step_below_top: 30 }), false);
    assert!(a.editor.range.is_none());
    // In note input a click still enters a note.
    a.editor.set_input_mode(true);
    let rev = a.editor.music_revision;
    a.click(None, Some(StaffPoint { page: 0, part: 0, quarter: 1.0, step_below_top: 4 }), false);
    assert!(a.editor.range.is_none() && a.editor.selection.is_some() && a.editor.music_revision > rev);
}

#[test]
fn transposing_the_score_a_passage_or_to_a_key() {
    let mut a = app(View::Page);
    let pitch = |a: &App, lane: usize, k: usize| a.editor.project.movements[0].lanes[lane].voices[0].events.iter().filter(|e| !e.is_rest()).nth(k).unwrap().heads[0].pitch;
    let name = |p: corinzia_model::Pitch| editor::pitch_name(p);
    assert_eq!(name(pitch(&a, 0, 0)), "E5");
    // A chord symbol goes along.
    a.editor.caret_lane = 0;
    a.editor.caret = corinzia_score::Frac::ZERO;
    a.editor.apply_popover(PopoverKind::Chord, "C").unwrap();
    // The whole score up a major second: D major, F sharp, chord D.
    a.editor.apply_popover(PopoverKind::Transpose, "up M2").unwrap();
    assert_eq!(a.editor.status, "The score transposed up a major 2nd");
    let m = &a.editor.project.movements[0];
    assert_eq!(m.keys[0].fifths, 2);
    assert_eq!(name(pitch(&a, 0, 0)), "F♯5");
    assert_eq!(name(pitch(&a, 1, 0)), "D3");
    assert_eq!(m.lanes[0].chords[0].text, "D");
    a.editor.undo();
    assert_eq!(a.editor.project.movements[0].keys[0].fifths, 0, "one undo step");
    // To E-flat: the nearer way is up a minor third.
    a.editor.apply_popover(PopoverKind::Transpose, "to Eb").unwrap();
    assert_eq!(a.editor.project.movements[0].keys[0].fifths, -3);
    assert_eq!(name(pitch(&a, 0, 0)), "G5");
    assert!(a.editor.apply_popover(PopoverKind::Transpose, "to Eb").is_err(), "already there");
    a.editor.undo();
    // A passage: the flute's first bar only, keys untouched.
    let id = a.editor.project.movements[0].lanes[0].voices[0].events[0].heads[0].id;
    a.editor.select(Some(id));
    a.editor.select_bar(0, corinzia_score::Frac::ZERO, false);
    a.editor.apply_popover(PopoverKind::Transpose, "down P8").unwrap();
    assert_eq!(a.editor.status, "The passage transposed down an octave");
    assert_eq!(name(pitch(&a, 0, 0)), "E4");
    assert_eq!(a.editor.project.movements[0].keys[0].fifths, 0);
    assert_eq!(name(pitch(&a, 1, 0)), "C3", "other staves stay");
    let later = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| e.start >= corinzia_score::Frac::int(1) && !e.is_rest()).unwrap();
    assert_eq!(name(later.heads[0].pitch), "E5", "bar 2 stays");
    assert!(a.editor.apply_popover(PopoverKind::Transpose, "sideways").is_err());
}

#[test]
fn filters_and_select_similar_pick_elements_to_edit() {
    let mut a = app(View::Page);
    let notes = |a: &App, lane: usize| a.editor.project.movements[0].lanes[lane].voices[0].events.iter().filter(|e| !e.is_rest()).cloned().collect::<Vec<_>>();
    let high: Vec<u64> = notes(&a, 0).iter().filter(|e| e.heads[0].pitch.midi_key() > 72).map(|e| e.heads[0].id).collect();
    assert!(high.len() > 3);
    // Ctrl+F "above C5": the flute's high notes, highlighted.
    let _ = a.update(Message::Act(Action::Popover(PopoverKind::Filter)));
    let _ = a.update(Message::Popover(PopoverMsg::Input("above C5".into())));
    let _ = a.update(Message::Popover(PopoverMsg::Submit));
    assert_eq!(a.editor.picked, high);
    assert_eq!(a.editor.status, format!("{} notes picked in the movement", high.len()));
    assert!(high.iter().all(|id| a.score.selected.contains(id)));
    // Edits apply to each: staccato, then up a step.
    a.editor.toggle_articulation(corinzia_score::score::art::STACCATO);
    let stacc = |a: &App| notes(a, 0).iter().filter(|e| e.articulations & corinzia_score::score::art::STACCATO != 0).count();
    assert_eq!(stacc(&a), high.len());
    let before: Vec<i32> = notes(&a, 0).iter().map(|e| e.heads[0].pitch.midi_key()).collect();
    a.editor.transpose_selection(1);
    let after: Vec<i32> = notes(&a, 0).iter().map(|e| e.heads[0].pitch.midi_key()).collect();
    assert_eq!(before.iter().zip(&after).filter(|(b, a)| b != a).count(), high.len(), "only the picked notes moved");
    a.editor.undo();
    a.editor.undo();
    assert_eq!(stacc(&a), 0);
    // Narrowing: among those picked, only E.
    a.editor.picked = high.clone();
    a.editor.filter("E").unwrap();
    assert!(a.editor.picked.len() < high.len() && !a.editor.picked.is_empty());
    // Delete takes the picked notes (rests in voice 1), one undo step.
    let n_rests = |a: &App| a.editor.project.movements[0].lanes[0].voices[0].events.iter().filter(|e| e.is_rest()).count();
    let (rests, picked) = (n_rests(&a), a.editor.picked.len());
    a.editor.delete_selection();
    assert!(n_rests(&a) > rests);
    assert_eq!(notes(&a, 0).len(), notes(&app(View::Page), 0).len() - picked);
    a.editor.undo();
    // Select similar from a dynamic: the same mark everywhere (mp: one).
    let first = notes(&a, 0)[0].id;
    a.editor.select(Some(corinzia_score::score::ids::dynamic(first)));
    let _ = a.update(Message::Act(Action::SelectSimilar));
    assert_eq!(a.editor.picked, vec![corinzia_score::score::ids::dynamic(first)]);
    // From a note: every note on its staff; a mark applies to all.
    a.editor.select(Some(notes(&a, 1)[0].heads[0].id));
    let _ = a.update(Message::Act(Action::SelectSimilar));
    assert_eq!(a.editor.picked.len(), notes(&a, 1).iter().map(|e| e.heads.len()).sum::<usize>());
    a.editor.set_dynamic(corinzia_model::dynamic_index("ff"));
    assert!(notes(&a, 1).iter().all(|e| e.dynamic == corinzia_model::dynamic_index("ff")));
    // Nothing found says so; Escape lets go.
    assert_eq!(a.editor.filter("dynamics sfz"), Err("No dynamics in the movement".into()));
    let _ = a.update(Message::Act(Action::Escape));
    assert!(a.editor.picked.is_empty());
}

#[test]
fn explode_and_reduce_move_music_between_staves() {
    use corinzia_model::{Event, EventKind, Head, Pitch};
    use corinzia_score::Frac;
    let project = crate::editor::instruments::new_project("T", "Violin, Viola, Cello, Piano", 2).unwrap();
    let mut ed = editor::Editor::new(project);
    // Lanes: violin, viola, cello, piano right hand, piano left hand.
    let chord = |id: u64, k: i64| Event { strings: vec![],
        id,
        kind: EventKind::Chord,
        start: Frac::new(k, 4),
        duration: Frac::new(1, 4),
        heads: [(0, 4), (2, 4), (4, 4), (0, 5)].iter().enumerate().map(|(n, &(step, octave))| Head { id: id * 10 + n as u64, pitch: Pitch { step, alter: 0, octave }, tie: false, velocity: 0 }).collect(),
        articulations: 0,
        dynamic: None,
        spans: 0,
        lyrics: vec![],
        graces: vec![],
        fingering: vec![],
    };
    let mut rh: Vec<Event> = (0..4).map(|k| chord(9000 + k as u64, k)).collect();
    rh.push(Event { strings: vec![], id: 9100, kind: EventKind::Rest, start: Frac::int(1), duration: Frac::int(1), heads: vec![], articulations: 0, dynamic: None, spans: 0, lyrics: vec![], graces: vec![], fingering: vec![] });
    ed.project.next_id = 100_000;
    ed.project.movements[0].lanes[3].voices[0].events = std::sync::Arc::new(rh);
    let top = |ed: &editor::Editor, lane: usize| ed.project.movements[0].lanes[lane].voices[0].events.iter().filter(|e| !e.is_rest()).map(|e| e.heads.iter().map(|h| editor::pitch_name(h.pitch)).collect::<Vec<_>>().join("-")).collect::<Vec<_>>();
    // Nothing selected, or one staff: says what to do.
    assert!(ed.explode().unwrap_err().contains("two or more staves"));
    // The chords onto violin, viola, cello and the right hand.
    ed.range = Some(editor::Range { lane_from: 0, lane_to: 3, from: Frac::ZERO, to: Frac::int(1) });
    ed.explode().unwrap();
    assert_eq!(top(&ed, 0), ["C5"; 4]);
    assert_eq!(top(&ed, 1), ["G4"; 4]);
    assert_eq!(top(&ed, 2), ["E4"; 4]);
    assert_eq!(top(&ed, 3), ["C4"; 4]);
    assert_eq!(ed.status, "Exploded onto 4 staves");
    // Reduce all five: onto the empty left hand, as the chords again.
    ed.range = Some(editor::Range { lane_from: 0, lane_to: 4, from: Frac::ZERO, to: Frac::int(1) });
    ed.reduce().unwrap();
    assert_eq!(top(&ed, 4), ["C4-E4-G4-C5"; 4]);
    assert_eq!(ed.status, "Reduced onto Piano");
    // Ids stay unique.
    let mut ids: Vec<u64> = ed.project.movements[0].lanes.iter().flat_map(|l| l.voices[0].events.iter().flat_map(|e| std::iter::once(e.id).chain(e.heads.iter().map(|h| h.id)))).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n);
    ed.undo();
    ed.undo();
    assert_eq!(top(&ed, 3), ["C4-E4-G4-C5"; 4], "one undo step each");
    assert!(top(&ed, 0).is_empty());
}

#[test]
fn beams_by_hand_and_by_the_meter() {
    use corinzia_score::score::span;
    let mut a = app(View::Page);
    // The flute's first bar: four eighths after the opening quarter.
    let evs = a.editor.project.movements[0].lanes[0].voices[0].events.clone();
    let eighth = evs.iter().find(|e| e.duration == corinzia_score::Frac::new(1, 8)).unwrap().heads[0].id;
    a.editor.select(Some(eighth));
    let _ = a.update(Message::Act(Action::Beam(span::NO_BEAM)));
    let e = |a: &App| a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| e.heads.first().is_some_and(|h| h.id == eighth)).unwrap().spans;
    assert_eq!(e(&a) & span::BEAMS, span::NO_BEAM);
    assert_eq!(a.editor.status, "No beam");
    let _ = a.update(Message::Act(Action::Beam(span::BEAM_BREAK)));
    assert_eq!(e(&a) & span::BEAMS, span::BEAM_BREAK, "one mode at a time");
    let _ = a.update(Message::Act(Action::Beam(0)));
    assert_eq!(e(&a) & span::BEAMS, 0);
    // A grouped meter from the Time popover, kept in the movement.
    a.editor.select(None);
    a.editor.caret = corinzia_score::Frac::ZERO;
    a.editor.apply_popover(PopoverKind::Time, "7/8 3+2+2").unwrap();
    let m = &a.editor.project.movements[0].meter[0];
    assert_eq!((m.num, m.den, m.beams[..3].to_vec()), (7, 8, vec![3, 2, 2]));
    assert!(a.editor.apply_popover(PopoverKind::Time, "7/8 3+3").is_err());
    a.engrave();
    assert!(!a.score.pages.is_empty());
}

#[test]
fn all_movements_one_after_another_in_the_view() {
    let mut a = app(View::Page);
    a.editor.add_movement();
    a.editor.rename_movement("II. Allegro");
    a.editor.switch_movement(0);
    a.sync();
    let one = a.score.pages.len();
    let _ = a.update(Message::Act(Action::AllMovements));
    a.sync();
    assert!(a.score.pages.len() > one, "both movements' pages");
    assert_eq!(a.score.page_movements.first(), Some(&0));
    assert_eq!(a.score.page_movements.last(), Some(&1));
    let second = a.score.page_movements.iter().position(|&m| m == 1).unwrap();
    assert_eq!(a.pages_of(1), second..a.score.pages.len());
    // The second movement's page is headed by its own title, not the work's.
    let texts = |p: &DisplayList| p.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.clone()) } else { None }).collect::<Vec<_>>();
    assert!(texts(&a.score.pages[second]).contains(&"II. Allegro".to_string()));
    assert!(!texts(&a.score.pages[second]).contains(&"Serenade (demo)".to_string()));
    // A click on it (empty paper, its first staff) edits that movement.
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: None, at: Some(StaffPoint { page: second, part: 0, quarter: 0.0, step_below_top: 4 }), shift: false }));
    assert_eq!(a.editor.movement, 1);
    // A click on a note of the first movement takes the editing back.
    let first_note = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| !e.is_rest()).unwrap().heads[0].id;
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(first_note), at: None, shift: false }));
    assert_eq!(a.editor.movement, 0);
    assert_eq!(a.editor.selection, Some(first_note));
    // Off again: one movement.
    let _ = a.update(Message::Act(Action::AllMovements));
    a.sync();
    assert_eq!(a.score.pages.len(), one);
}

#[test]
fn a_shown_part_whose_player_goes_shows_the_full_score() {
    let mut a = app(View::Page);
    let cello = a.editor.project.players[1].id;
    let _ = a.update(Message::SetPart(Some(cello)));
    let _ = a.update(Message::Players(PlayersMsg::Open));
    let _ = a.update(Message::Players(PlayersMsg::Remove(1)));
    let _ = a.update(Message::Players(PlayersMsg::Apply));
    assert_eq!(a.score.part, None);
    assert_eq!(a.editor.project.movements[0].lanes.len(), 1);
    a.engrave();
    assert!(!a.score.pages.is_empty());
}

#[test]
fn lyrics_and_chords_are_typed_as_a_stream() {
    let mut a = app(View::Page);
    let flute = a.editor.project.movements[0].lanes[0].voices[0].events.clone();
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(flute[0].heads[0].id), at: None, shift: false }));
    key(&mut a, "ctrl+l");
    assert_eq!(a.score.popover.as_ref().unwrap().kind, PopoverKind::Lyrics);
    type_into_popover(&mut a, "Glo-ri-a in ");
    let ev = &a.editor.project.movements[0].lanes[0].voices[0].events;
    let syl: Vec<(String, bool)> = ev.iter().take(4).map(|e| e.lyrics.first().map(|l| (l.text.clone(), l.hyphen)).unwrap_or_default()).collect();
    assert_eq!(syl, vec![("Glo".into(), true), ("ri".into(), true), ("a".into(), false), ("in".into(), false)]);
    assert_eq!(a.editor.selection, Some(ev[4].heads[0].id), "the popover moved on to the fifth note");
    let _ = a.update(Message::Popover(PopoverMsg::Close));
    // Chord symbols on the cello from its first note, moving on with space.
    let cello = a.editor.project.movements[0].lanes[1].voices[0].events.clone();
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(cello[0].heads[0].id), at: None, shift: false }));
    key(&mut a, "ctrl+k");
    type_into_popover(&mut a, "C G7/b "); // a lower-case bass letter is fine
    type_into_popover(&mut a, "Hm ");
    assert!(a.score.popover.as_ref().unwrap().error.as_deref().is_some_and(|e| e.starts_with("Chord symbol not understood")));
    assert_eq!(a.score.popover.as_ref().unwrap().input, "Hm", "the bad input stays for correction");
    let chords: Vec<String> = a.editor.movement().unwrap().lanes[1].chords.iter().map(|c| c.text.clone()).collect();
    assert_eq!(chords, vec!["C", "G7/B"]);
    let _ = a.update(Message::Popover(PopoverMsg::Close));
    // A chord symbol is clickable: select it and delete it.
    let id = a.editor.movement().unwrap().lanes[1].chords[1].id;
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let item = a.score.pages[0].items.iter().find(|i| matches!(i, Item::Text { id: t, .. } if *t == id)).unwrap();
    let r = item.bounds(corinzia_layout::font::Font::bravura());
    let at = iced::Point::new((r[0] + r[2]) / 2.0 + origins[0].x, (r[1] + r[3]) / 2.0 + origins[0].y);
    assert_eq!(score_view::hit_test(&a.score.pages, &origins, at), Some(id));
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(id), at: None, shift: false }));
    key(&mut a, "del");
    assert_eq!(a.editor.movement().unwrap().lanes[1].chords.len(), 1);
    // Both reach MusicXML.
    let xml = String::from_utf8(files::export(&a.editor.project, 0, files::Format::MusicXml, false).unwrap()).unwrap();
    assert!(xml.contains("<lyric number=\"1\"><syllabic>begin</syllabic><text>Glo</text></lyric>"));
    assert!(xml.contains("<syllabic>end</syllabic><text>a</text>"));
    assert!(xml.contains("<harmony><root><root-step>C</root-step></root><kind text=\"\">major</kind></harmony>"));
    if let Ok(dir) = std::env::var("CORINZIA_EXPORT_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("lyrics.musicxml"), &xml).unwrap();
        std::fs::write(std::path::Path::new(&dir).join("lyrics.pdf"), files::export(&a.editor.project, 0, files::Format::Pdf, false).unwrap()).unwrap();
    }
}

#[test]
fn hairpins_are_selected_dragged_by_their_ends_and_deleted() {
    use corinzia_score::score::{ids, span};
    let mut a = app(View::Page);
    a.command("select bar 2 staff 1").unwrap();
    let _ = a.act(Action::Hairpin { crescendo: true });
    a.sync();
    let flute = |a: &App| a.editor.movement().unwrap().lanes[0].voices[0].events.to_vec();
    let start = flute(&a).iter().find(|e| e.spans & span::CRESC_START != 0).expect("a crescendo").id;
    let pid = ids::hairpin(start);
    // Its strokes carry its own id: a click on one selects it, not a note.
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let (page, mid) = a.score.pages.iter().enumerate().find_map(|(k, p)| p.items.iter().find_map(|i| match i {
        Item::Line { from, to, id, .. } if *id == pid => Some((k, iced::Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0))),
        _ => None,
    })).expect("the hairpin is drawn");
    let desk = iced::Point::new(mid.x + origins[page].x, mid.y + origins[page].y);
    assert_eq!(score_view::hit_test(&a.score.pages, &origins, desk), Some(pid));
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(pid), at: None, shift: false }));
    assert_eq!(a.editor.selected_hairpin(), Some(start));
    assert!(a.score.selected.contains(&pid), "drawn selected");
    let handles = score_view::slur_handles(&a.score.pages, &origins, pid);
    assert_eq!(handles.len(), 2, "a handle at each end");
    assert!(handles[0].1.x < handles[1].1.x);
    // Dragging the end to bar 3's third beat ends it there.
    let _ = a.update(Message::Canvas(ViewEvent::SlurDrag { handle: crate::editor::SlurHandle::End, at: score_view::StaffPoint { page: 0, part: 0, quarter: 10.0, step_below_top: 0 } }));
    let _ = a.update(Message::Canvas(ViewEvent::SlurDragEnd));
    let ends: Vec<_> = flute(&a).iter().filter(|e| e.spans & span::HAIRPIN_END != 0).map(|e| e.start).collect();
    assert_eq!(ends, [corinzia_score::Frac::new(5, 2)], "the end mark moved to bar 3, beat 3");
    // Alt+→ moves its start a note later, keeping it selected.
    let _ = a.act(Action::Nudge(1));
    let new_start = flute(&a).iter().find(|e| e.spans & span::CRESC_START != 0).unwrap().id;
    assert_ne!(new_start, start);
    assert_eq!(a.editor.selected_hairpin(), Some(new_start));
    // Delete removes it and its end mark; undo brings it back.
    let _ = a.act(Action::Delete);
    assert!(flute(&a).iter().all(|e| e.spans & (span::CRESC_START | span::HAIRPIN_END) == 0));
    let _ = a.act(Action::Undo);
    assert!(flute(&a).iter().any(|e| e.spans & span::CRESC_START != 0));
}

/// A time signature is selected (and highlighted) by a click or a
/// right-click, whose menu hides it: the bars still count, but the
/// signature is not engraved and its room goes; a faint sign (on screen
/// only) stands for it, whose menu shows it again.
#[test]
fn a_time_signature_is_selected_and_hidden_from_its_menu() {
    use corinzia_score::score::ids;
    let mut a = app(View::Page);
    let font = corinzia_layout::font::Font::bravura();
    let centre = |i: &Item| {
        let r = i.bounds(font);
        iced::Point::new((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
    };
    let shown = |a: &App| a.score.pages[0].items.iter().find(|i| ids::as_meter(i.id()) == Some(0)).map(centre);
    let sign = |a: &App| a.score.pages[0].signposts.iter().find(|i| ids::as_meter(i.id()) == Some(0)).map(centre);
    let first_note = |a: &App| a.score.pages[0].items.iter().filter_map(|i| match i { Item::Glyph { at, id, .. } if *id != 0 && a.editor.locate(*id).is_some() => Some(at.x), _ => None }).fold(f32::MAX, f32::min);
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let at = shown(&a).expect("the 4/4, with its meter's id");
    // A click selects it, highlighted.
    let hit = score_view::hit_test(&a.score.pages, &origins, at);
    assert_eq!(hit, Some(ids::meter(0)));
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit, at: score_view::locate(&a.score.pages, &origins, at), shift: false }));
    assert!(a.score.selected.contains(&ids::meter(0)));
    // A right-click: selected, and its menu.
    let context = |a: &mut App, at: iced::Point| {
        let origins = score_view::page_origins(&a.score.pages, a.page_column());
        let target = score_view::context_target(&a.score.pages, &origins, at).expect("a time signature there");
        assert_eq!(target, score_view::ContextTarget::Time(Some(0)));
        let screen = iced::Point::new(at.x * 10.0, at.y * 10.0);
        let _ = a.update(Message::Canvas(ViewEvent::Context { target, at: score_view::locate(&a.score.pages, &origins, at), screen }));
    };
    a.editor.clear_selection();
    a.sync();
    context(&mut a, at);
    assert!(a.score.menu.is_some_and(|m| !m.hidden) && a.score.selected.contains(&ids::meter(0)));
    // Hidden: gone from the page (and the print), its room with it; the
    // bars still 4/4.
    let before = first_note(&a);
    let _ = a.update(Message::Menu(MenuMsg::Hide(true)));
    a.sync();
    let m = a.editor.movement().unwrap();
    assert!(m.meter[0].hidden && (m.meter[0].num, m.meter[0].den) == (4, 4));
    assert!(shown(&a).is_none(), "not engraved");
    assert!(first_note(&a) < before - 1.0, "its room gone: {} against {before}", first_note(&a));
    // Its sign (on screen only): right-clicked, its menu shows it again.
    let s = sign(&a).expect("a sign where it stands");
    context(&mut a, s);
    assert!(a.score.menu.is_some_and(|m| m.hidden));
    let _ = a.update(Message::Menu(MenuMsg::Hide(false)));
    a.sync();
    assert!(shown(&a).is_some() && sign(&a).is_none());
    // Change… opens the time signature's popover.
    let at = shown(&a).unwrap();
    context(&mut a, at);
    let _ = a.update(Message::Menu(MenuMsg::Change));
    assert_eq!(a.score.popover.as_ref().map(|p| p.kind), Some(PopoverKind::Time));
}

/// A tempo mark is selected by a right-click, whose menu hides it (still
/// played) or changes it; hidden, a faint sign stands for it.
#[test]
fn a_tempo_mark_is_hidden_and_shown_from_its_menu() {
    use corinzia_score::score::ids;
    let mut a = app(View::Page);
    let font = corinzia_layout::font::Font::bravura();
    let centre = |i: &Item| {
        let r = i.bounds(font);
        iced::Point::new((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
    };
    let shown = |a: &App| a.score.pages[0].items.iter().find(|i| ids::as_tempo(i.id()) == Some(0)).map(centre);
    let sign = |a: &App| a.score.pages[0].signposts.iter().find(|i| ids::as_tempo(i.id()) == Some(0)).map(centre);
    let context = |a: &mut App, at: iced::Point| {
        let origins = score_view::page_origins(&a.score.pages, a.page_column());
        let target = score_view::context_target(&a.score.pages, &origins, at).expect("a tempo mark there");
        assert_eq!(target, score_view::ContextTarget::Tempo(0));
        let _ = a.update(Message::Canvas(ViewEvent::Context { target, at: score_view::locate(&a.score.pages, &origins, at), screen: iced::Point::new(10.0, 10.0) }));
    };
    let at = shown(&a).expect("the demo's Andante");
    context(&mut a, at);
    assert!(a.score.menu.is_some_and(|m| m.what == Marked::Tempo(0) && !m.hidden));
    assert!(a.score.selected.contains(&ids::tempo(0)));
    let _ = a.update(Message::Menu(MenuMsg::Hide(true)));
    a.sync();
    let t = &a.editor.movement().unwrap().tempo[0];
    assert!(t.mark_hidden && !t.hidden, "hidden by hand, not a followed tempo");
    assert!(shown(&a).is_none());
    let s = sign(&a).expect("its sign");
    context(&mut a, s);
    assert!(a.score.menu.is_some_and(|m| m.hidden));
    let _ = a.update(Message::Menu(MenuMsg::Hide(false)));
    a.sync();
    assert!(shown(&a).is_some() && sign(&a).is_none());
    // Change… opens its popover with its words.
    let at = shown(&a).unwrap();
    context(&mut a, at);
    let _ = a.update(Message::Menu(MenuMsg::Change));
    assert_eq!(a.score.popover.as_ref().map(|p| p.kind), Some(PopoverKind::Tempo));
}

/// The keypad opens with F9, turns its pages, is dragged by its title bar
/// (kept on screen) and put away.
#[test]
fn the_keypad_opens_pages_and_drags() {
    let mut a = app(View::Page);
    assert!(!a.prefs.keypad);
    let _ = a.update(Message::Act(Action::Keypad));
    assert!(a.prefs.keypad);
    let (x0, y0) = a.keypad_at();
    let _ = a.update(Message::Keypad(KeypadMsg::Page(2)));
    assert_eq!(a.score.keypad.page, 2);
    let _ = a.update(Message::Keypad(KeypadMsg::Page(9)));
    assert_eq!(a.score.keypad.page, 2, "no such page");
    // Taken by its title bar anywhere; dragged 100 px left and 50 down.
    let _ = a.update(Message::Keypad(KeypadMsg::Grab));
    let at = iced::Point::new(x0 + 40.0, y0 + 10.0);
    let _ = a.update(Message::Keypad(KeypadMsg::Drag(at)));
    assert_eq!(a.keypad_at(), (x0, y0), "the first move only finds where it was taken");
    let _ = a.update(Message::Keypad(KeypadMsg::Drag(iced::Point::new(at.x - 100.0, at.y + 50.0))));
    let _ = a.update(Message::Keypad(KeypadMsg::Release));
    let (x1, y1) = a.keypad_at();
    assert!((x1 - (x0 - 100.0)).abs() < 0.5 && (y1 - (y0 + 50.0)).abs() < 0.5, "{x0},{y0} -> {x1},{y1}");
    assert!(a.score.keypad.grab.is_none());
    // Never dragged off the score's area: the title bar stays in it.
    let _ = a.update(Message::Keypad(KeypadMsg::Grab));
    let _ = a.update(Message::Keypad(KeypadMsg::Drag(iced::Point::new(x1 + 5.0, y1 + 5.0))));
    let _ = a.update(Message::Keypad(KeypadMsg::Drag(iced::Point::new(-500.0, 99999.0))));
    let (x2, y2) = a.keypad_at();
    let v = a.viewport();
    assert_eq!(x2, 0.0);
    assert!(y2 + KEYPAD_TITLE <= v.height + 0.5 && y2 > 0.0);
    let _ = a.update(Message::Keypad(KeypadMsg::Release));
    // A selected note's own values are lit on the keypad.
    let ev = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| !e.heads.is_empty()).unwrap().clone();
    a.editor.select(Some(ev.heads[0].id));
    let (e, voice, _) = a.editor.selected_event().unwrap();
    assert_eq!((e.id, voice), (ev.id, 1));
    let _ = a.update(Message::Keypad(KeypadMsg::Close));
    assert!(!a.prefs.keypad);
}

/// "%" in the barline popover writes a bar as a repeat of the one before:
/// the sign in place of the notes, which follow the bar they repeat (and
/// play). "%2" repeats two bars, signed on the barline between them;
/// "slashes" writes a slash a beat; "normal" brings the notes back.
#[test]
fn bar_repeats_and_slashes_from_the_barline_popover() {
    use corinzia_layout::font::Glyph;
    let mut a = app(View::Page);
    let count = |a: &App, g: Glyph| a.score.pages.iter().flat_map(|p| p.items.iter()).filter(|i| matches!(i, Item::Glyph { glyph, .. } if *glyph == g.codepoint())).count();
    let lane = 0;
    let bar_notes = |a: &App, b: usize| {
        let m = a.editor.movement().unwrap();
        let starts = corinzia_edit::bar_starts(m);
        let (s, e) = (starts[b - 1], starts[b]);
        m.lanes[lane].voices[0].events.iter().filter(|x| x.start >= s && x.start < e).map(|x| (x.start - s, x.duration, x.heads.iter().map(|h| h.pitch).collect::<Vec<_>>())).collect::<Vec<_>>()
    };
    assert!(!bar_notes(&a, 2).is_empty());
    a.editor.select_bars(3, 3, lane..=lane).unwrap();
    a.editor.apply_popover(PopoverKind::Barline, "%").unwrap();
    a.sync();
    assert_eq!(bar_notes(&a, 3), bar_notes(&a, 2), "the repeat holds the bar it repeats");
    assert_eq!(count(&a, Glyph::Repeat1Bar), 1);
    // Bar 2 changed: bar 3 follows.
    a.editor.select_bars(2, 2, lane..=lane).unwrap();
    a.editor.transpose_selection(1);
    a.sync();
    assert_eq!(bar_notes(&a, 3), bar_notes(&a, 2));
    // Two bars repeated: one sign, on the barline between them.
    a.editor.select_bars(5, 6, lane..=lane).unwrap();
    a.editor.apply_popover(PopoverKind::Barline, "%2").unwrap();
    a.sync();
    assert_eq!(count(&a, Glyph::Repeat2Bars), 1);
    assert_eq!(bar_notes(&a, 5), bar_notes(&a, 3));
    // Slashes: a slash a beat (4/4).
    a.editor.select_bars(8, 8, lane..=lane).unwrap();
    a.editor.apply_popover(PopoverKind::Barline, "slashes").unwrap();
    a.sync();
    assert_eq!(count(&a, Glyph::NoteheadSlash), 4);
    // Back to notes.
    a.editor.select_bars(3, 8, lane..=lane).unwrap();
    a.editor.apply_popover(PopoverKind::Barline, "normal").unwrap();
    a.sync();
    assert_eq!(count(&a, Glyph::Repeat1Bar) + count(&a, Glyph::Repeat2Bars) + count(&a, Glyph::NoteheadSlash), 0);
    // Nothing before the first bar to repeat.
    a.editor.select_bars(1, 1, lane..=lane).unwrap();
    assert!(a.editor.apply_popover(PopoverKind::Barline, "%").is_err());
}

/// A text frame from its popover, retyped by double-click (its text in
/// the popover) and deleted; a blank page.
#[test]
fn frames_are_added_retyped_and_deleted() {
    let mut a = app(View::Page);
    let pages = a.score.pages.len();
    a.editor.select_bars(2, 2, 0..=0).unwrap();
    a.editor.apply_popover(PopoverKind::Frame, "Act II | Scene 1").unwrap();
    a.sync();
    let id = a.editor.selection.unwrap();
    let shown = |a: &App| a.score.pages.iter().flat_map(|p| p.items.iter()).filter_map(|i| match i { Item::Text { text, id: t, .. } if *t == id => Some(text.clone()), _ => None }).collect::<Vec<_>>();
    assert_eq!(shown(&a), ["Act II", "Scene 1"]);
    assert_eq!(a.editor.item_text(id), Some((PopoverKind::Frame, "Act II | Scene 1".into())));
    a.editor.edit_item(id, "Act III").unwrap();
    a.sync();
    assert_eq!(shown(&a), ["Act III"]);
    a.editor.select(Some(id));
    a.editor.delete_selection();
    a.sync();
    assert!(shown(&a).is_empty() && a.editor.movement().unwrap().frames.is_empty());
    // A blank page adds a page.
    a.editor.select_bars(2, 2, 0..=0).unwrap();
    a.editor.add_blank_page().unwrap();
    a.sync();
    assert_eq!(a.score.pages.len(), pages + 2, "the blank page, and the music after it on a new page");
}

/// Figured bass, a Roman numeral, a chord diagram and harp pedals from
/// their popovers; a numeral retyped; transposing leaves numerals and
/// figures alone.
#[test]
fn figures_numerals_diagrams_and_harp_pedals_from_their_popovers() {
    use corinzia_model::SymbolKind;
    let mut a = app(View::Page);
    let first = a.editor.movement().unwrap().lanes[0].voices[0].events[0].heads[0].id;
    a.editor.select(Some(first));
    a.editor.apply_popover(PopoverKind::Figures, "6 4").unwrap();
    a.editor.apply_popover(PopoverKind::Roman, "I64").unwrap();
    a.editor.apply_popover(PopoverKind::Fret, "G").unwrap();
    a.editor.apply_popover(PopoverKind::Harp, "D C# Bb | E F G A").unwrap();
    a.sync();
    let syms = |a: &App| a.editor.movement().unwrap().lanes.iter().flat_map(|l| l.chords.iter()).map(|c| (c.kind, c.text.clone(), c.id)).collect::<Vec<_>>();
    let s = syms(&a);
    for k in [SymbolKind::Figures, SymbolKind::Roman, SymbolKind::Fret, SymbolKind::Harp] {
        assert!(s.iter().any(|x| x.0 == k), "{k:?} in {s:?}");
    }
    let roman = s.iter().find(|x| x.0 == SymbolKind::Roman).unwrap().2;
    assert_eq!(a.editor.item_text(roman), Some((PopoverKind::Roman, "I64".into())));
    a.editor.edit_item(roman, "V7").unwrap();
    a.editor.select_all();
    a.editor.transpose_selection(1);
    a.sync();
    let s = syms(&a);
    assert!(s.iter().any(|x| x.0 == SymbolKind::Roman && x.1 == "V7"));
    assert!(s.iter().any(|x| x.0 == SymbolKind::Figures && x.1 == "6 4"));
    // Drawn: the diagram's dots, and the numeral.
    let items: Vec<&Item> = a.score.pages.iter().flat_map(|p| p.items.iter()).collect();
    assert!(items.iter().any(|i| matches!(i, Item::Text { text, .. } if text == "V")));
}

/// A small staff; an ossia over a passage (its music copied in), drawn
/// only over that passage, not played, saved and removed.
#[test]
fn small_staves_and_ossias() {
    let mut a = app(View::Page);
    let lanes = a.editor.movement().unwrap().lanes.len();
    a.editor.select_bars(1, 1, 1..=1).unwrap();
    a.editor.toggle_small_staff().unwrap();
    assert_eq!(a.editor.movement().unwrap().lanes[1].size, 0.75);
    a.sync();
    assert!(a.score.pages[0].staves.iter().any(|s| (s.space - 0.75).abs() < 1e-6));
    // An ossia over bar 2 of the first staff.
    a.editor.select_bars(2, 2, 0..=0).unwrap();
    a.editor.add_ossia().unwrap();
    a.sync();
    let m = a.editor.movement().unwrap();
    assert_eq!(m.lanes.len(), lanes + 1);
    assert!(m.lanes[0].ossia && !m.lanes[1].ossia);
    let starts = corinzia_edit::bar_starts(m);
    let notes = |li: usize| m.lanes[li].voices.iter().flat_map(|v| v.events.iter()).filter(|e| !e.is_rest() && e.start >= starts[1] && e.start < starts[2]).map(|e| e.heads.iter().map(|h| h.pitch).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(notes(0), notes(1), "bar 2 copied into the ossia");
    // Drawn over bar 2 only: a short staff on the first system.
    let p = &a.score.pages[0];
    let first_system: Vec<_> = p.staves.iter().filter(|s| s.system == 0).collect();
    let short = first_system.iter().filter(|s| s.right - s.left < first_system.iter().map(|x| x.right - x.left).fold(0.0, f32::max) * 0.6).count();
    assert_eq!(short, 1, "{first_system:?}");
    // Not played: the notes of bar 2 sound once.
    let perf = corinzia_perform::perform(a.editor.movement().unwrap());
    let q2 = corinzia_edit::bar_starts(a.editor.movement().unwrap())[1];
    let start_q = q2.num as f64 * 4.0 / q2.den as f64;
    let ossia_ids: Vec<u64> = a.editor.movement().unwrap().lanes[0].voices.iter().flat_map(|v| v.events.iter()).flat_map(|e| e.heads.iter().map(|h| h.id)).collect();
    assert!(perf.notes.iter().all(|n| !ossia_ids.contains(&n.element)), "the ossia is silent (from {start_q})");
    // Saved and loaded with the project.
    let dir = std::env::temp_dir().join(format!("corinzia-ossia-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("o.project");
    corinzia_model::store::save(&a.editor.project, &path).unwrap();
    let back = corinzia_model::store::load(&path).unwrap();
    assert!(back.movements[0].lanes[0].ossia && (back.movements[0].lanes[2].size - 0.75).abs() < 1e-6);
    let _ = std::fs::remove_dir_all(&dir);
    // Removed again.
    a.editor.caret_lane = 0;
    a.editor.clear_selection();
    a.editor.remove_ossia().unwrap();
    assert_eq!(a.editor.movement().unwrap().lanes.len(), lanes);
}

/// With a small staff and an ossia in the orchestra, barlines stay upright
/// and slurs on full-size staves keep their thickness.
#[test]
fn small_staves_and_ossias_leave_barlines_and_slurs_alone() {
    let thickness = |a: &App| -> std::collections::HashMap<u64, f32> {
        a.score.pages[0].items.iter().filter_map(|i| match i { Item::Crescent { c1, d1, id, .. } => Some((*id, (c1.y - d1.y).abs())), _ => None }).collect()
    };
    let plain = App::new(demo::orchestra(), None, View::Page, String::new());
    let mut a = App::new(demo::orchestra(), None, View::Page, String::new());
    a.editor.select_bars(1, 1, 2..=2).unwrap();
    a.editor.toggle_small_staff().unwrap();
    a.editor.select_bars(2, 3, 9..=9).unwrap();
    a.editor.add_ossia().unwrap();
    a.sync();
    for i in &a.score.pages[0].items {
        if let Item::Line { from, to, id: 0, .. } = i {
            if (to.y - from.y).abs() > 3.0 {
                assert!((from.x - to.x).abs() < 0.01, "a barline bent: {from:?} {to:?}");
            }
        }
    }
    let (before, after) = (thickness(&plain), thickness(&a));
    let violin_slurs: Vec<u64> = a.editor.movement().unwrap().slurs.iter().map(|s| s.id).collect();
    let mut checked = 0;
    for id in violin_slurs {
        if let (Some(b), Some(t)) = (before.get(&id), after.get(&id)) {
            assert!((b - t).abs() < 0.05, "slur {id}: {b} then {t}");
            checked += 1;
        }
    }
    assert!(checked > 0);
}

/// With another music font, a time signature still answers a right-click.
#[test]
fn time_signatures_answer_right_clicks_in_every_music_font() {
    use corinzia_layout::font::MusicFont;
    for f in MusicFont::ALL {
        let mut p = demo::project();
        p.layout.music_font = f.name().into();
        let a = App::new(p, None, View::Page, String::new());
        let origins = score_view::page_origins(&a.score.pages, a.page_column());
        let font = corinzia_layout::font::Font::bravura();
        let digit = a.score.pages[0].items.iter().find(|i| matches!(i, Item::Glyph { id, .. } if corinzia_score::score::ids::as_meter(*id).is_some())).expect("a time signature");
        let r = digit.bounds(font);
        let at = iced::Point::new(origins[0].x + (r[0] + r[2]) / 2.0, origins[0].y + (r[1] + r[3]) / 2.0);
        assert!(matches!(score_view::context_target(&a.score.pages, &origins, at), Some(score_view::ContextTarget::Time(_))), "{f:?}");
    }
}

/// The Panorama strip holds everything on it: nothing is drawn outside it.
#[test]
fn the_panorama_strip_holds_all_its_marks() {
    let a = App::new(demo::orchestra(), None, View::Panorama, String::new());
    let l = &a.score.pages[0];
    let font = corinzia_layout::font::Font::bravura();
    for it in l.items.iter().chain(&l.signposts) {
        let r = it.bounds(font);
        assert!(r[0] >= -0.01 && r[1] >= -0.01 && r[2] <= l.width + 0.01 && r[3] <= l.height + 0.01, "outside the strip ({} x {}): {it:?}", l.width, l.height);
    }
}

/// A click on a notehead selects that note, even when the pointer wanders
/// a little between press and release; a click on the staff between notes
/// selects the bar; a band around one note selects the note.
#[test]
fn a_click_on_a_notehead_selects_the_note_even_if_the_hand_moves() {
    use iced::mouse::{Button, Cursor, Event as M};
    use iced::widget::canvas::{Event, Program};
    let mut a = App::new(demo::orchestra(), None, View::Page, String::new());
    let origins = score_view::page_origins(&a.score.pages, a.page_column());
    let font = corinzia_layout::font::Font::bravura();
    let px = a.score.zoom * score_view::BASE_PX;
    let screen = |a: &App, x: f32, y: f32| iced::Point::new((origins[0].x + x) * px + a.score.pan.x, (origins[0].y + y) * px + a.score.pan.y);
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1600.0, 1000.0));
    // Press at `p`, wander by `d`, release.
    let click = |a: &mut App, p: iced::Point, d: iced::Vector| {
        let mut st = score_view::Interaction::default();
        let msg = {
            let view = a.score_view();
            let _ = view.update(&mut st, &Event::Mouse(M::ButtonPressed(Button::Left)), bounds, Cursor::Available(p));
            let _ = view.update(&mut st, &Event::Mouse(M::CursorMoved { position: p + d }), bounds, Cursor::Available(p + d));
            view.update(&mut st, &Event::Mouse(M::ButtonReleased(Button::Left)), bounds, Cursor::Available(p + d)).and_then(|x| x.into_inner().0)
        };
        if let Some(m) = msg {
            let _ = a.update(Message::Canvas(m));
        }
    };
    // A whole note (its passage would be the whole bar).
    let whole = a.score.pages[0].items.iter().find(|i| matches!(i, Item::Glyph { glyph, id, .. } if *id != 0 && (glyph & !corinzia_layout::font::FONT_FLAGS) == corinzia_layout::font::Glyph::NoteheadWhole.codepoint())).unwrap().clone();
    let r = whole.bounds(font);
    let centre = screen(&a, (r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    for d in [iced::Vector::new(0.0, 0.0), iced::Vector::new(3.0, 2.0), iced::Vector::new(7.0, 0.0), iced::Vector::new(-5.0, 5.0)] {
        a.editor.clear_selection();
        click(&mut a, centre, d);
        assert_eq!(a.editor.selection, Some(whole.id()), "moved {d:?}");
        assert!(a.editor.range.is_none(), "moved {d:?}: not the bar");
    }
    // The staff between notes: the bar.
    let st = a.score.pages[0].staves.iter().find(|s| s.part == 0).unwrap().clone();
    let gap = screen(&a, st.left + 12.0, st.top + 1.5);
    a.editor.clear_selection();
    click(&mut a, gap, iced::Vector::new(0.0, 0.0));
    assert!(a.editor.range.is_some() || a.editor.selection.is_some());
}

#[test]
fn a_notehead_dragged_up_or_down_takes_the_pitch_there() {
    let mut a = app(View::Page);
    let head = |a: &App, id: u64| a.editor.project.movements[0].lanes[0].voices[0].events.iter().flat_map(|e| e.heads.clone()).find(|h| h.id == id).unwrap();
    let id = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| !e.heads.is_empty()).unwrap().heads[0].id;
    let from = head(&a, id).pitch;
    // The drag passes through a step on its way to two.
    for steps in [1, 2] {
        let _ = a.update(Message::Canvas(ViewEvent::PitchDrag { id, steps }));
    }
    let _ = a.update(Message::Canvas(ViewEvent::PitchDragEnd));
    let to = head(&a, id).pitch;
    assert_eq!(corinzia_edit::diatonic(to), corinzia_edit::diatonic(from) + 2);
    assert_eq!(a.editor.selection, Some(id));
    assert_eq!(a.editor.undo_label(), Some("Pitch"));
    a.editor.undo();
    assert_eq!(head(&a, id).pitch, from, "one drag, one undo step");
    // Dragged back to where it began: the pitch it had.
    a.editor.redo();
    let _ = a.update(Message::Canvas(ViewEvent::PitchDrag { id, steps: -1 }));
    let _ = a.update(Message::Canvas(ViewEvent::PitchDrag { id, steps: 0 }));
    let _ = a.update(Message::Canvas(ViewEvent::PitchDragEnd));
    assert_eq!(head(&a, id).pitch, to);
}

/// With a passage or picked notes selected, dragging one of their
/// noteheads moves them all by as many steps; one outside the selection
/// moves alone.
#[test]
fn dragging_a_selected_note_moves_the_whole_selection() {
    let mut a = app(View::Page);
    let heads = |a: &App| -> Vec<(u64, i32)> {
        a.editor.project.movements[0].lanes[0].voices[0].events.iter().flat_map(|e| e.heads.iter().map(|h| (h.id, corinzia_edit::diatonic(h.pitch)))).collect()
    };
    let before = heads(&a);
    let evs: Vec<_> = a.editor.project.movements[0].lanes[0].voices[0].events.iter().filter(|e| !e.heads.is_empty()).cloned().collect();
    // The first bar of the top staff as a passage.
    a.editor.select_bar(0, evs[0].start, false);
    let r = a.editor.range.unwrap();
    let inside: Vec<u64> = evs.iter().filter(|e| r.from <= e.start && e.start < r.to).flat_map(|e| e.heads.iter().map(|h| h.id)).collect();
    assert!(inside.len() > 1, "a bar with several notes");
    let id = inside[inside.len() - 1];
    for steps in [1, 2] {
        let _ = a.update(Message::Canvas(ViewEvent::PitchDrag { id, steps }));
    }
    let _ = a.update(Message::Canvas(ViewEvent::PitchDragEnd));
    let after = heads(&a);
    for (h, d) in &before {
        let now = after.iter().find(|x| x.0 == *h).unwrap().1;
        assert_eq!(now, if inside.contains(h) { d + 2 } else { *d }, "head {h}");
    }
    assert!(a.editor.range.is_some(), "the passage stays selected");
    a.editor.undo();
    assert_eq!(heads(&a), before, "one drag, one undo step");
    // Picked notes (as Select similar leaves them): the two picked move.
    let picked = vec![inside[0], inside[1]];
    a.editor.clear_selection();
    a.editor.picked = picked.clone();
    let _ = a.update(Message::Canvas(ViewEvent::PitchDrag { id: picked[0], steps: -1 }));
    let _ = a.update(Message::Canvas(ViewEvent::PitchDragEnd));
    for (h, d) in heads(&a) {
        let was = before.iter().find(|x| x.0 == h).unwrap().1;
        assert_eq!(d, if picked.contains(&h) { was - 1 } else { was });
    }
}

/// A dynamic dragged from the panel onto a note goes on that note; one let
/// go where it was taken is a click; one dropped off the music, nowhere.
#[test]
fn a_dynamic_dragged_onto_a_note_goes_there() {
    use crate::app::CarryMsg;
    let mut a = app(View::Page);
    let ev = a.editor.project.movements[0].lanes[0].voices[0].events.iter().filter(|e| !e.heads.is_empty()).nth(1).unwrap().clone();
    let id = ev.heads[0].id;
    let screen = head_on_screen(&a, id);
    let window = iced::Point::new(screen.x + a.side_width() + crate::splitter::SIZE, screen.y + TOOLBAR_HEIGHT + 1.0);
    assert_eq!(a.note_at_window(window), Some(id));
    let carry = |a: &mut App, path: &[iced::Point]| {
        let _ = a.update(Message::Act(Action::Carry(Box::new(Action::Dynamic(Some(5))), "f".into())));
        for p in path {
            let _ = a.update(Message::Carry(CarryMsg::Move(*p)));
        }
        let _ = a.update(Message::Carry(CarryMsg::Drop));
    };
    let dynamic = |a: &App| a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| e.id == ev.id).unwrap().dynamic;
    carry(&mut a, &[iced::Point::new(20.0, 400.0), window]);
    assert_eq!(dynamic(&a), Some(5));
    assert!(a.score.carry.is_none());
    // Off the music: nothing changes.
    a.editor.undo();
    carry(&mut a, &[iced::Point::new(20.0, 400.0), iced::Point::new(10.0, 10.0)]);
    assert_eq!(dynamic(&a), None);
    assert_eq!(a.editor.status, "Drop it on a note");
}

/// The navigator opens with F10; a press in its miniature centres the view
/// there; it is dragged by its title bar and put away.
#[test]
fn the_navigator_shows_the_place_pressed() {
    use crate::app::NavMsg;
    let mut a = app(View::Page);
    let _ = a.update(Message::Act(Action::Navigator));
    assert!(a.prefs.navigator);
    let at = iced::Point::new(30.0, 40.0);
    let _ = a.update(Message::Navigator(NavMsg::Jump(at)));
    let v = a.viewport();
    let scale = a.score.zoom * score_view::BASE_PX;
    let centre = iced::Point::new((v.width / 2.0 - a.score.pan.x) / scale, (v.height / 2.0 - a.score.pan.y) / scale);
    assert!(centre.distance(at) < 0.01, "{centre:?}");
    let (x0, y0) = a.navigator_at();
    let _ = a.update(Message::Navigator(NavMsg::Grab));
    let _ = a.update(Message::Navigator(NavMsg::Drag(iced::Point::new(x0 + 20.0, y0 + 5.0))));
    let _ = a.update(Message::Navigator(NavMsg::Drag(iced::Point::new(x0 - 80.0, y0 - 105.0))));
    let _ = a.update(Message::Navigator(NavMsg::Release));
    let (x1, y1) = a.navigator_at();
    assert!((x1 - (x0 - 100.0)).abs() < 0.5 && (y1 - (y0 - 110.0)).abs() < 0.5, "{x0},{y0} -> {x1},{y1}");
    let _ = a.update(Message::Navigator(NavMsg::Close));
    assert!(!a.prefs.navigator);
}

/// A triad, every way the guide gives: in note input C then Alt+3 Alt+3,
/// or Shift+E Shift+G; outside note input on the selected note (or the
/// Add to chord popover); below with Alt+Shift; and a note already there.
#[test]
fn triads_are_written_by_intervals_letters_and_the_panel() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    let chord_at = |a: &App, start: corinzia_score::Frac| -> Vec<(i8, i8)> {
        let ev = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| e.start == start && !e.heads.is_empty()).unwrap().clone();
        ev.heads.iter().map(|h| (h.pitch.step, h.pitch.octave)).collect()
    };
    // The keys: Alt+3 is an interval; Alt+Shift+3 ('#') one below.
    assert_eq!(keys::map(&Key::Character("3".into()), Modifiers::ALT, true), Some(Action::AddInterval(3)));
    assert_eq!(keys::map(&Key::Character("#".into()), Modifiers::ALT | Modifiers::SHIFT, false), Some(Action::AddInterval(-3)));
    assert_eq!(keys::map(&Key::Named(Named::F3), Modifiers::empty(), false), Some(Action::ShowPanel(1)));
    // Note input: C, a third and a third.
    let mut a = app(View::Page);
    let _ = a.act(Action::SetInput(true));
    let start = a.editor.caret;
    let _ = a.act(Action::Note { step: 0, chord: false });
    let _ = a.act(Action::AddInterval(3));
    let _ = a.act(Action::AddInterval(3));
    let c = chord_at(&a, start);
    assert_eq!(c.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 2, 4], "C E G: {c:?}");
    assert!(a.editor.status.contains("third above"), "{}", a.editor.status);
    // The next note follows the chord, not inside it.
    let after = a.editor.caret;
    assert!(after > start);
    // Letters: D, then Shift+F and Shift+A (D F A).
    let _ = a.act(Action::Note { step: 1, chord: false });
    let _ = a.act(Action::Note { step: 3, chord: true });
    let _ = a.act(Action::Note { step: 5, chord: true });
    assert_eq!(chord_at(&a, after).iter().map(|x| x.0).collect::<Vec<_>>(), [1, 3, 5]);
    // Outside note input, on the selected note.
    let _ = a.act(Action::SetInput(false));
    let first = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| e.start == start).unwrap().heads[0].id;
    a.editor.select(Some(first));
    let _ = a.act(Action::AddInterval(8));
    let top = chord_at(&a, start).last().copied().unwrap();
    assert_eq!(top.0, 4, "an octave above the top note, G, is G");
    // Below the bottom: a third under C is A.
    let _ = a.act(Action::AddInterval(-3));
    assert_eq!(chord_at(&a, start).first().unwrap().0, 5);
    // Nothing selected: told how.
    a.editor.clear_selection();
    let _ = a.act(Action::AddInterval(3));
    assert!(a.editor.status.starts_with("Select a note"));
}

/// Chords several notes at a time: the Add to chord popover (Alt+I)
/// measures each interval from the chord's lowest note, a bare number in
/// the key and a quality exactly; in note input Shift+click adds the
/// clicked pitch to the chord, above or below, rather than overwriting it.
#[test]
fn chords_from_the_intervals_popover_and_shift_clicks() {
    use iced::keyboard::{Key, Modifiers};
    let heads_at = |a: &App, start: corinzia_score::Frac| -> Vec<(i8, i8, i8)> {
        let ev = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| e.start == start && !e.heads.is_empty()).unwrap().clone();
        ev.heads.iter().map(|h| (h.pitch.step, h.pitch.alter, h.pitch.octave)).collect()
    };
    assert_eq!(keys::map(&Key::Character("i".into()), Modifiers::ALT, true), Some(Action::Popover(PopoverKind::Intervals)));
    let mut a = app(View::Page);
    let _ = a.act(Action::SetInput(true));
    let start = a.editor.caret;
    let _ = a.act(Action::Note { step: 0, chord: false });
    let c = heads_at(&a, start)[0];
    // "3 5": a triad on C, in one undo step.
    a.editor.apply_popover(PopoverKind::Intervals, "3 5").unwrap();
    assert_eq!(heads_at(&a, start).iter().map(|h| h.0).collect::<Vec<_>>(), [0, 2, 4]);
    let _ = a.act(Action::Undo);
    assert_eq!(heads_at(&a, start).len(), 1, "one undo takes both notes away");
    // Exact qualities: a minor third (E♭) and a perfect fifth over C.
    a.editor.apply_popover(PopoverKind::Intervals, "m3, P5").unwrap();
    assert_eq!(heads_at(&a, start), [c, (2, -1, c.2), (4, 0, c.2)]);
    assert!(a.editor.apply_popover(PopoverKind::Intervals, "m3").is_err(), "E♭ is there already");
    // Below the lowest note: an octave under C.
    a.editor.apply_popover(PopoverKind::Intervals, "-8").unwrap();
    assert_eq!(heads_at(&a, start)[0], (0, 0, c.2 - 1));
    // Nonsense, or notes there already, is an error and changes nothing.
    assert!(a.editor.apply_popover(PopoverKind::Intervals, "banana").is_err());
    assert!(a.editor.apply_popover(PopoverKind::Intervals, "").is_err());
    assert_eq!(heads_at(&a, start).len(), 4);
    // The caret shows chord mode with a +.
    let _ = a.act(Action::ChordMode);
    assert!(a.editor.chord_mode);
    let _ = a.act(Action::ChordMode);

    // Shift+click in note input: the clicked pitch joins the chord, above
    // and below, and the first note stays.
    let mut a = app(View::Page);
    a.sync();
    let _ = a.act(Action::SetInput(true));
    let start = a.editor.caret;
    let q = crate::app::quarters(start);
    a.click(None, Some(StaffPoint { page: 0, part: 0, quarter: q, step_below_top: 6 }), false);
    let first = heads_at(&a, start);
    assert_eq!(first.len(), 1);
    a.click(None, Some(StaffPoint { page: 0, part: 0, quarter: q, step_below_top: 2 }), true);
    a.click(None, Some(StaffPoint { page: 0, part: 0, quarter: q, step_below_top: 9 }), true);
    let h = heads_at(&a, start);
    assert_eq!(h.len(), 3, "two notes added, none overwritten: {h:?}");
    assert!(h.contains(&first[0]));
    assert!(h[0] != first[0] && h[2] != first[0], "one below and one above the first note: {h:?}");
}

/// A text box: added on the page in view and typed into, engraved there
/// (wrapping at its width), moved and widened by dragging, one undo step
/// per gesture, deleted; never played.
#[test]
fn text_boxes_are_added_typed_moved_resized_and_deleted() {
    use crate::app::TextBoxMsg;
    let mut a = app(View::Page);
    let notes_before = corinzia_perform::perform(&a.editor.project.movements[0]).notes.len();
    let _ = a.act(Action::AddTextBox);
    let id = a.score.text_box.expect("selected");
    assert!(a.score.text_edit.is_some(), "its card is open");
    // Typed into, letter by letter.
    let words = "Edited from the first edition; bowings are editorial";
    for n in 1..=words.len() {
        a.text_box(TextBoxMsg::Edit(words[..n].to_string()));
    }
    a.text_box(TextBoxMsg::Done);
    let box_ = a.editor.annotation(id).unwrap().clone();
    assert_eq!(box_.text, "Edited from the first edition; bowings are editorial");
    assert_eq!(a.editor.undo_label(), Some("Type text"));
    // On the page, in lines no wider than the box.
    let page = a.pages_of(a.editor.movement).start + box_.page;
    let lines: Vec<String> = a.score.pages[page].items.iter().filter_map(|it| match it {
        corinzia_layout::display::Item::Text { text, id: i, .. } if *i == id => Some(text.clone()),
        _ => None,
    }).collect();
    assert!(lines.len() >= 2, "wrapped: {lines:?}");
    assert_eq!(lines.join(" "), box_.text);
    // Dragged 5 spaces right and 3 down, then widened by 10: two undo steps.
    let _ = a.update(Message::Canvas(ViewEvent::BoxDrag { id, resize: false, by: iced::Vector::new(2.0, 1.0) }));
    let _ = a.update(Message::Canvas(ViewEvent::BoxDrag { id, resize: false, by: iced::Vector::new(3.0, 2.0) }));
    let _ = a.update(Message::Canvas(ViewEvent::BoxDragEnd));
    let _ = a.update(Message::Canvas(ViewEvent::BoxDrag { id, resize: true, by: iced::Vector::new(10.0, 0.0) }));
    let _ = a.update(Message::Canvas(ViewEvent::BoxDragEnd));
    let moved = a.editor.annotation(id).unwrap().clone();
    assert_eq!((moved.x - box_.x, moved.y - box_.y, moved.width - box_.width), (5.0, 3.0, 10.0));
    a.editor.undo();
    assert_eq!(a.editor.annotation(id).unwrap().width, box_.width);
    a.editor.undo();
    assert_eq!((a.editor.annotation(id).unwrap().x, a.editor.annotation(id).unwrap().y), (box_.x, box_.y));
    // The music plays as before.
    assert_eq!(corinzia_perform::perform(&a.editor.project.movements[0]).notes.len(), notes_before);
    // Selected, Delete removes it.
    a.score.text_box = Some(id);
    let _ = a.act(Action::Delete);
    assert!(a.editor.annotation(id).is_none());
    // Not in Panorama: told why.
    a.score.view = View::Panorama;
    let _ = a.act(Action::AddTextBox);
    assert!(a.editor.status.contains("Page view"));
}

#[test]
fn a_click_on_a_rest_in_note_input_writes_a_note_over_it() {
    let p = crate::editor::instruments::new_project("Solo", "Flute", 2).unwrap();
    let mut a = App::new(p, None, View::Page, String::new());
    let rest = a.editor.project.movements[0].lanes[0].voices[0].events[0].id;
    assert!(a.editor.is_rest(rest));
    // Out of note input, the rest is selected.
    a.click(Some(rest), Some(StaffPoint { page: 0, part: 0, quarter: 0.0, step_below_top: 4 }), false);
    assert_eq!(a.editor.selection, Some(rest));
    // In note input, a note takes its place.
    a.editor.set_input_mode(true);
    a.click(Some(rest), Some(StaffPoint { page: 0, part: 0, quarter: 0.0, step_below_top: 4 }), false);
    let first = &a.editor.project.movements[0].lanes[0].voices[0].events[0];
    assert!(!first.is_rest(), "the rest was written over");
    assert_eq!(first.start, Frac::ZERO);
}

/// The Festival's last page: the slurs over the first violins' high notes
/// keep clear of the timpani's dynamics and hairpins above them (a slur
/// was once counted as the timpani's, and the staves came too close).
#[test]
fn the_festival_ending_has_no_collision_between_timpani_and_violins() {
    let mut a = app(View::Page);
    let _ = a.update(Message::OpenDemo(0));
    a.sync();
    let page = a.score.pages.last().expect("pages").clone();
    let font = corinzia_layout::font::Font::bravura();
    let staves = &page.staves;
    // The timpani: the staff above the first violins' (the strings' first).
    let violins = staves.iter().map(|s| s.part).max().unwrap() - 4;
    let (timp, vln) = (staves.iter().find(|s| s.part == violins - 1).unwrap().top, staves.iter().find(|s| s.part == violins).unwrap().top);
    assert!(vln > timp + 4.0);
    let slurs: Vec<_> = page.items.iter().filter(|i| matches!(i, corinzia_layout::display::Item::Crescent { .. })).map(|i| (i.bounds(font), i)).filter(|(r, _)| r[1] > timp + 4.0 && r[3] < vln).collect();
    assert!(!slurs.is_empty(), "the violins' slurs on the last page");
    let under: Vec<_> = page.items.iter().filter(|i| !matches!(i, corinzia_layout::display::Item::Crescent { .. })).map(|i| (i.bounds(font), i)).filter(|(r, _)| r[1] > timp + 4.5 && r[3] < timp + 9.0).collect();
    assert!(!under.is_empty(), "the timpani's dynamics");
    // Ink, not boxes: a mark may tuck into a slur's box, as in LilyPond.
    let ink = |i: &corinzia_layout::display::Item| corinzia_layout::shape::item_pair(i, font);
    for (d, di) in &under {
        for (s, si) in &slurs {
            let (p, q) = (ink(di), ink(si));
            let overlap = d[0] < s[2] && s[0] < d[2] && d[1] < s[3] && s[1] < d[3] && p.down.distance(&q.up, 0.0) > 0.01 && q.down.distance(&p.up, 0.0) > 0.01;
            assert!(!overlap, "timpani mark {d:?} meets violin slur {s:?}");
        }
    }
}

/// A divisi over bar 2 of the first staff: a division staff (the music
/// copied in) in the systems of that bar alone, "div." and "unis." on the
/// main staff, saved and loaded; on one staff instead, no staff added to
/// the page; undone again with "unis.".
#[test]
fn divisi_staves_come_and_go() {
    let mut a = app(View::Page);
    let lanes = a.editor.movement().unwrap().lanes.len();
    let per_system = |a: &App| {
        let mut n: std::collections::BTreeMap<(usize, u32), usize> = Default::default();
        for (pi, p) in a.score.pages.iter().enumerate() {
            for s in &p.staves {
                *n.entry((pi, s.system)).or_default() += 1;
            }
        }
        n.into_values().collect::<Vec<_>>()
    };
    a.sync();
    let before = per_system(&a);
    a.editor.select_bars(2, 2, 0..=0).unwrap();
    a.editor.divide(2, false).unwrap();
    a.sync();
    let m = a.editor.movement().unwrap();
    assert_eq!(m.lanes.len(), lanes + 1);
    assert_eq!((m.lanes[1].division, m.lanes[0].divisi.len()), (2, 1));
    let after = per_system(&a);
    assert_eq!(after[0], before[0] + 1, "the division staff in the first system");
    if before.len() > 1 {
        assert_eq!(after[1..], before[1..], "and nowhere else");
    }
    let texts: Vec<String> = a.score.pages[0].items.iter().filter_map(|i| match i { Item::Text { text, .. } => Some(text.clone()), _ => None }).collect();
    assert!(texts.iter().any(|t| t == "div.") && texts.iter().any(|t| t == "unis."));
    // Saved and loaded.
    let dir = std::env::temp_dir().join(format!("corinzia-divisi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("d.project");
    corinzia_model::store::save(&a.editor.project, &path).unwrap();
    let back = corinzia_model::store::load(&path).unwrap();
    assert_eq!(back.movements[0].lanes[1].division, 2);
    assert_eq!(back.movements[0].lanes[0].divisi, a.editor.movement().unwrap().lanes[0].divisi);
    let _ = std::fs::remove_dir_all(&dir);
    // On one staff: written as voices, the staff not shown.
    a.editor.select_bars(2, 2, 0..=0).unwrap();
    a.editor.divide(2, true).unwrap();
    a.sync();
    assert_eq!(per_system(&a), before);
    // United again.
    a.editor.select_bars(2, 2, 0..=0).unwrap();
    a.editor.unite().unwrap();
    a.sync();
    assert_eq!(a.editor.movement().unwrap().lanes.len(), lanes);
    assert!(a.editor.movement().unwrap().lanes[0].divisi.is_empty());
}
