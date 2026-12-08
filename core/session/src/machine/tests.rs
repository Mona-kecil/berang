use super::*;

fn voice(engine: Engine) -> Voice {
    Voice {
        engine,
        name: "Test".into(),
    }
}

fn machine() -> Machine {
    Machine::new(voice(Engine::Phonon), 1.0, 300, false, None)
}

fn send(player: &mut Machine, command: Command) {
    player.command(command, |_| true);
}

fn page(selection: Option<Selection>) -> Page {
    Page {
        title: "Test page".into(),
        subtitle: None,
        key: Some("test-page".into()),
        blocks: vec!["First paragraph.".into(), "Second paragraph.".into()],
        start: 0,
        resume: false,
        selection,
    }
}

fn press_play(player: &mut Machine) {
    send(player, Command::PlayPause);
    send(
        player,
        Command::Authorized {
            id: player.id,
            result: Ok(()),
        },
    );
}

fn finish_load(player: &mut Machine) {
    assert_eq!(player.snapshot.status, Status::Loading);
    assert!(player.loaded(player.id, Ok(player.snapshot.voice.clone()), &|_| true));
}

fn capture(player: &mut Machine, page: Page) {
    send(
        player,
        Command::Captured {
            id: player.id,
            result: Ok(Some(page)),
        },
    );
}

fn start_text(player: &mut Machine) {
    send(
        player,
        Command::ReadText("First paragraph.\nSecond paragraph.".into()),
    );
    if player.snapshot.status == Status::Loading {
        finish_load(player);
    }
    assert_eq!(player.snapshot.status, Status::Playing);
}

fn ui(effect: &Effect) -> Option<&Event> {
    match effect {
        Effect::Ui(event) => Some(event),
        _ => None,
    }
}

fn jumped(player: &Machine) -> bool {
    player
        .effects
        .iter()
        .any(|effect| matches!(ui(effect), Some(Event::Jumped)))
}

#[test]
fn fixed_rejects_the_old_engines_load_and_preserves_the_waiting_read() {
    // Player.tla, Fixed=FALSE: press play, choose B during the load for A, then finish the load for A.
    let mut player = machine();
    press_play(&mut player);
    let old = player.id;
    assert_eq!(player.snapshot.status, Status::Loading);
    send(
        &mut player,
        Command::Choose {
            voice: voice(Engine::Kitten),
            clip: Some("clip.m4a".into()),
        },
    );
    assert!(!player.loaded(old, Ok(voice(Engine::Phonon)), &|_| true));
    assert_eq!(player.loaded, None);
    assert_eq!(player.snapshot.failure, None);
    finish_load(&mut player);
    let id = player.id;
    send(&mut player, Command::Authorized { id, result: Ok(()) });
    capture(&mut player, page(None));
    assert_eq!(player.snapshot.status, Status::Playing);
    assert_eq!(player.loaded, Some(Engine::Kitten));
}

#[test]
fn stage_on_drop_requires_read_even_after_the_voice_finishes_loading() {
    // Player.tla, StageOnDrop=FALSE: drop a file, then finish loading the voice the drop started.
    let mut player = machine();
    send(
        &mut player,
        Command::Stage {
            path: "file:///test.txt".into(),
            title: "Test".into(),
        },
    );
    let stage = player.stage_id;
    send(
        &mut player,
        Command::Staged {
            id: stage,
            result: Ok(page(None)),
        },
    );
    assert!(
        !player
            .effects
            .iter()
            .any(|effect| matches!(effect, Effect::Load { .. } | Effect::Play { .. }))
    );
    assert!(!player.loaded(player.id, Ok(voice(Engine::Phonon)), &|_| true));
    assert_eq!(player.snapshot.status, Status::Idle);
    assert!(player.snapshot.staged.is_some());
    send(&mut player, Command::ReadStaged { from_start: false });
    finish_load(&mut player);
    assert_eq!(player.snapshot.status, Status::Playing);
    assert!(player.snapshot.staged.is_none());
}

#[test]
fn show_recognizing_keeps_the_player_visible_during_ocr() {
    // Player.tla, ShowRecognizing=FALSE: press play, then finish the voice load onto the OCR path.
    let mut player = machine();
    press_play(&mut player);
    finish_load(&mut player);
    let ocr = player.id;
    send(&mut player, Command::Recognizing { id: ocr });
    assert_eq!(player.snapshot.status, Status::Recognizing);
    send(&mut player, Command::ReadText("The latest text.".into()));
    send(
        &mut player,
        Command::Captured {
            id: ocr,
            result: Err("No text".to_string().into()),
        },
    );
    assert_eq!(player.snapshot.status, Status::Playing);
    assert_eq!(player.snapshot.failure, None);
}

#[test]
fn recheck_rejects_a_timer_that_woke_before_a_new_read() {
    // Warm.tla, Recheck=FALSE: load, stop, request a new reading, then fire the old timer.
    let mut player = machine();
    start_text(&mut player);
    send(&mut player, Command::Stop);
    let (timer, _) = player.warm.unwrap();
    start_text(&mut player);
    player.warm_expired(timer);
    assert_eq!(player.loaded, Some(Engine::Phonon));
    assert_eq!(player.snapshot.status, Status::Playing);
}

#[test]
fn recheck_rejects_a_timer_after_choosing_always() {
    let mut player = machine();
    start_text(&mut player);
    send(&mut player, Command::Stop);
    let (timer, _) = player.warm.unwrap();
    send(&mut player, Command::KeepReady(0));
    player.warm_expired(timer);
    assert_eq!(player.loaded, Some(Engine::Phonon));
}

#[test]
fn reload_loads_before_playing_after_an_evicted_pause() {
    // Warm.tla, Reload=FALSE: load, pause, expire the keep-ready timer, then resume.
    let mut player = machine();
    start_text(&mut player);
    send(&mut player, Command::PlayPause);
    let (timer, _) = player.warm.unwrap();
    player.warm_expired(timer);
    assert_eq!(player.loaded, None);
    player.effects.clear();
    send(&mut player, Command::PlayPause);
    assert_eq!(player.snapshot.status, Status::Loading);
    assert!(
        !player
            .effects
            .iter()
            .any(|effect| matches!(effect, Effect::Resume | Effect::Play { .. }))
    );
    finish_load(&mut player);
    assert_eq!(player.snapshot.status, Status::Playing);
}

#[test]
fn remember_treats_the_selection_present_at_start_as_old() {
    // Jump.tla, Remember=FALSE: select text, start reading, then press the shortcut again.
    let mut player = machine();
    press_play(&mut player);
    finish_load(&mut player);
    let selection = Selection {
        page: player.id,
        block: 0,
        text: "First".into(),
    };
    capture(&mut player, page(Some(selection.clone())));
    send(&mut player, Command::ReadShortcut(Some(selection)));
    assert_eq!(player.snapshot.status, Status::Paused);
    assert!(!jumped(&player));
}

#[test]
fn ask_read_page_rejects_a_selection_on_a_different_page_version() {
    // Jump.tla, AskReadPage=FALSE: start, change the page, select text there, then press the shortcut.
    let mut player = machine();
    press_play(&mut player);
    finish_load(&mut player);
    capture(&mut player, page(None));
    let selection = Selection {
        page: player.id + 1,
        block: 0,
        text: "Changed".into(),
    };
    send(&mut player, Command::ReadShortcut(Some(selection)));
    assert_eq!(player.snapshot.status, Status::Paused);
    assert!(!jumped(&player));
}

#[test]
fn a_new_selection_jumps_once_and_the_next_press_pauses() {
    let mut player = machine();
    press_play(&mut player);
    finish_load(&mut player);
    capture(&mut player, page(None));
    let selection = Selection {
        page: player.id,
        block: 1,
        text: "Second".into(),
    };
    send(&mut player, Command::ReadShortcut(Some(selection.clone())));
    assert!(jumped(&player));
    assert_eq!(player.snapshot.reading.as_ref().unwrap().block, 1);
    player.effects.clear();
    send(&mut player, Command::ReadShortcut(Some(selection)));
    assert!(!jumped(&player));
    assert_eq!(player.snapshot.status, Status::Paused);
}

#[test]
fn a_capture_keeps_its_tag_across_voice_loading() {
    let mut player = machine();
    send(&mut player, Command::ReadWindow(11));
    let id = player.id;
    send(&mut player, Command::Authorized { id, result: Ok(()) });
    finish_load(&mut player);
    assert!(player.effects.iter().any(|effect| matches!(
        ui(effect),
        Some(Event::Capture { id: command_id, source: Source::WindowRequest(11) })
            if *command_id == id
    )));
}

#[test]
fn a_silent_voice_install_does_not_play_an_audition() {
    let mut player = machine();
    let kitten = voice(Engine::Kitten);
    player.command(
        Command::Download {
            engine: kitten.engine,
            then: Some(VoiceChoice::Silent(kitten.clone())),
        },
        |_| false,
    );
    player.installed(player.id, kitten.engine, Ok(()), &|_| true);
    assert_eq!(player.snapshot.voice, kitten);
    assert_eq!(player.snapshot.status, Status::Idle);
    assert!(!player.effects.iter().any(|effect| matches!(
        (effect, ui(effect)),
        (_, Some(Event::PlayClip { .. })) | (Effect::Play { .. } | Effect::Load { .. }, _)
    )));
}

#[test]
fn a_second_shortcut_press_stops_a_read_still_waiting_for_text() {
    let mut player = machine();
    send(&mut player, Command::ReadWindowShortcut(1));
    assert!(player.work.is_some());
    send(&mut player, Command::ReadWindowShortcut(2));
    assert!(player.work.is_none());
    assert_eq!(player.snapshot.status, Status::Idle);
    send(&mut player, Command::ReadWindowShortcut(3));
    assert!(player.work.is_some());
}

#[test]
fn a_shortcut_press_after_a_failure_reads_again() {
    let mut player = machine();
    player.fail("No text.".to_owned().into());
    assert_eq!(player.snapshot.status, Status::Failed);
    send(&mut player, Command::ReadWindowShortcut(1));
    assert!(player.work.is_some());
}

#[test]
fn preload_keeps_idle_and_arms_the_keep_ready_timer() {
    // Preload.tla, PreloadKeepsIdle; Warm.tla, PreloadFinishes.
    let mut player = machine();
    send(&mut player, Command::Preload);
    assert_eq!(player.snapshot.status, Status::Idle);
    assert!(player.work.is_none());
    let load_id = player
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Load { id, .. } => Some(*id),
            _ => None,
        })
        .expect("preload emitted Effect::Load");
    assert!(player.loaded(load_id, Ok(voice(Engine::Phonon)), &|_| true));
    assert_eq!(player.snapshot.status, Status::Idle);
    assert_eq!(player.loaded, Some(Engine::Phonon));
    assert!(player.warm.is_some());
}

#[test]
fn preload_check_load_engine_rejects_stale_engine_after_switch() {
    // Preload.tla, CheckLoadEngine=FALSE.
    let mut player = machine();
    send(&mut player, Command::Preload);
    let load_id = player
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Load { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap();
    send(&mut player, Command::SelectVoice(voice(Engine::Kitten)));
    assert!(!player.loaded(load_id, Ok(voice(Engine::Phonon)), &|_| true));
    assert_eq!(player.loaded, None);
    assert_eq!(player.snapshot.status, Status::Idle);
    assert_eq!(player.snapshot.failure, None);
}

#[test]
fn read_adopts_in_flight_preload_and_captures_in_parallel() {
    // Preload.tla: adopting a matching preload avoids a second Effect::Load while capturing in parallel.
    let mut player = machine();
    send(&mut player, Command::Preload);
    let load_id = player
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Load { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap();
    player.effects.clear();
    send(&mut player, Command::ReadWindowShortcut(7));
    assert!(player.work.is_some());
    assert!(
        !player
            .effects
            .iter()
            .any(|effect| matches!(effect, Effect::CancelLoad))
    );
    let req_id = player.id;
    send(
        &mut player,
        Command::Authorized {
            id: req_id,
            result: Ok(()),
        },
    );
    assert_eq!(player.snapshot.status, Status::Loading);
    assert!(
        !player
            .effects
            .iter()
            .any(|effect| matches!(effect, Effect::Load { .. } | Effect::CancelLoad))
    );
    assert!(player.effects.iter().any(|effect| matches!(
        ui(effect),
        Some(Event::Capture { id, source: Source::WindowRequest(7) }) if *id == req_id
    )));
    // Capture finishes before voice load: stays Loading until load completes.
    capture(&mut player, page(None));
    assert_eq!(player.snapshot.status, Status::Loading);
    assert!(player.loaded(load_id, Ok(voice(Engine::Phonon)), &|_| true));
    assert_eq!(player.snapshot.status, Status::Playing);
    assert_eq!(player.loaded, Some(Engine::Phonon));
}

#[test]
fn discard_stale_capture_drops_buffered_page_when_replaced_during_load() {
    // Preload.tla, DiscardStaleCapture=FALSE and CheckCaptureId=FALSE.
    let mut player = machine();
    send(&mut player, Command::ReadWindow(1));
    let first_id = player.id;
    send(
        &mut player,
        Command::Authorized {
            id: first_id,
            result: Ok(()),
        },
    );
    let mut first_page = page(None);
    first_page.title = "First page".into();
    capture(&mut player, first_page);
    assert_eq!(player.snapshot.status, Status::Loading);
    send(&mut player, Command::ReadText("Latest request.".into()));
    assert!(player.loaded(first_id, Ok(voice(Engine::Phonon)), &|_| true));
    assert_eq!(player.snapshot.status, Status::Playing);
    assert_eq!(
        player.snapshot.reading.as_ref().unwrap().title,
        "Sample text"
    );
    assert!(
        player
            .effects
            .iter()
            .any(|effect| matches!(ui(effect), Some(Event::DiscardPage)))
    );
}

#[test]
fn preload_failure_leaves_the_player_idle() {
    let mut player = machine();
    send(&mut player, Command::Preload);
    let load_id = player
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Load { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap();
    assert!(!player.loaded(load_id, Err("No runtime".into()), &|_| true));
    assert_eq!(player.snapshot.status, Status::Idle);
    assert_eq!(player.snapshot.failure, None);
    assert_eq!(player.loaded, None);
}

fn read_window_then_typed_text_during_load(player: &mut Machine) -> u64 {
    send(player, Command::ReadWindow(1));
    let window_id = player.id;
    send(
        player,
        Command::Authorized {
            id: window_id,
            result: Ok(()),
        },
    );
    assert_eq!(player.snapshot.status, Status::Loading);
    send(player, Command::ReadText("Typed request.".into()));
    window_id
}

fn assert_typed_request_plays(player: &mut Machine, load_id: u64) {
    assert_eq!(player.snapshot.status, Status::Loading);
    assert!(player.loaded(load_id, Ok(voice(Engine::Phonon)), &|_| true));
    assert_eq!(player.snapshot.status, Status::Playing);
    assert_eq!(
        player.snapshot.reading.as_ref().unwrap().title,
        "Sample text"
    );
}

#[test]
fn an_empty_capture_of_a_replaced_read_does_not_cancel_the_waiting_request() {
    // Preload.tla, QueuedGetsNewId=FALSE.
    let mut player = machine();
    let window_id = read_window_then_typed_text_during_load(&mut player);
    assert_ne!(player.id, window_id);
    send(
        &mut player,
        Command::Captured {
            id: window_id,
            result: Ok(None),
        },
    );
    assert_typed_request_plays(&mut player, window_id);
}

#[test]
fn a_failed_capture_of_a_replaced_read_does_not_fail_the_waiting_request() {
    // Preload.tla, QueuedGetsNewId=FALSE.
    let mut player = machine();
    let window_id = read_window_then_typed_text_during_load(&mut player);
    send(
        &mut player,
        Command::Captured {
            id: window_id,
            result: Err("Old window failed.".to_string().into()),
        },
    );
    assert_eq!(player.snapshot.failure, None);
    assert_typed_request_plays(&mut player, window_id);
}

#[test]
fn a_waiting_request_cancels_the_capture_of_the_read_it_replaced() {
    let mut player = machine();
    send(&mut player, Command::ReadWindow(1));
    let window_id = player.id;
    send(
        &mut player,
        Command::Authorized {
            id: window_id,
            result: Ok(()),
        },
    );
    player.effects.clear();
    send(&mut player, Command::ReadText("Typed request.".into()));
    assert!(
        player
            .effects
            .iter()
            .any(|effect| matches!(ui(effect), Some(Event::CancelCapture)))
    );
}

fn loaded_machine() -> Machine {
    let mut player = machine();
    send(&mut player, Command::Preload);
    let load_id = player
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Load { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap();
    assert!(player.loaded(load_id, Ok(voice(Engine::Phonon)), &|_| true));
    player
}

#[test]
fn a_preload_is_not_work() {
    let mut player = machine();
    send(&mut player, Command::Preload);
    assert!(!player.working());
    let load_id = player.preloading.as_ref().unwrap().id;
    assert!(player.loaded(load_id, Ok(voice(Engine::Phonon)), &|_| true));
    assert!(!player.working());
}

#[test]
fn a_capture_that_finds_nothing_ends_the_work() {
    let mut player = loaded_machine();
    send(&mut player, Command::ReadWindow(1));
    assert!(player.working());
    let id = player.id;
    send(&mut player, Command::Authorized { id, result: Ok(()) });
    assert_eq!(player.snapshot.status, Status::Idle);
    assert!(player.working());
    let id = player.id;
    send(
        &mut player,
        Command::Captured {
            id,
            result: Ok(None),
        },
    );
    assert_eq!(player.snapshot.status, Status::Idle);
    assert!(!player.working());
}

#[test]
fn a_second_press_ends_the_work_without_leaving_idle() {
    let mut player = loaded_machine();
    send(&mut player, Command::ReadWindowShortcut(1));
    assert_eq!(player.snapshot.status, Status::Idle);
    assert!(player.working());
    send(&mut player, Command::ReadWindowShortcut(1));
    assert_eq!(player.snapshot.status, Status::Idle);
    assert!(!player.working());
}

#[test]
fn a_failure_and_a_pause_are_not_work() {
    let mut player = loaded_machine();
    press_play(&mut player);
    capture(&mut player, page(None));
    assert_eq!(player.snapshot.status, Status::Playing);
    assert!(player.working());
    send(&mut player, Command::PlayPause);
    assert_eq!(player.snapshot.status, Status::Paused);
    assert!(!player.working());
    send(&mut player, Command::PlayPause);
    assert!(player.working());
    let id = player.id;
    player.finished(id, Err("Device lost.".into()));
    assert_eq!(player.snapshot.status, Status::Failed);
    assert!(!player.working());
}
