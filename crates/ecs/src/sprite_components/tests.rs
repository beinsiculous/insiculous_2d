use super::*;

/// A three-cell sheet with a one-shot and a looping clip.
fn animation() -> SpriteAnimation {
    SpriteAnimation::new(SheetGrid::new(3, 1))
        .with_clip("hurt", AnimationClip::new(vec![0, 1, 2], 10.0).with_looping(false))
        .with_clip("walk", AnimationClip::new(vec![0, 1, 2], 10.0))
}

#[test]
fn test_cell_at_wraps_a_looping_clip_and_holds_a_one_shot() {
    let looping = AnimationClip::new(vec![4, 5, 6], 10.0);
    let one_shot = AnimationClip::new(vec![4, 5, 6], 10.0).with_looping(false);

    for (elapsed, looped, held) in [(0.0, 4, 4), (0.15, 5, 5), (0.25, 6, 6), (0.35, 4, 6), (9.05, 4, 6)] {
        assert_eq!(looping.cell_at(elapsed), Some(looped), "looping at {elapsed}s");
        assert_eq!(one_shot.cell_at(elapsed), Some(held), "one-shot at {elapsed}s");
    }
    assert_eq!(looping.position_at(0.35), Some(0));
    assert_eq!(one_shot.position_at(0.35), Some(2));
}

#[test]
fn test_cell_at_treats_negative_and_nan_time_as_zero() {
    let clip = AnimationClip::new(vec![7, 8], 4.0);
    assert_eq!(clip.cell_at(-3.0), Some(7));
    assert_eq!(clip.cell_at(f32::NAN), Some(7));
    assert_eq!(clip.cell_at(f32::INFINITY), clip.cell_at(f32::MAX), "saturates, never panics");
}

#[test]
fn test_cell_at_is_none_for_a_clip_that_cannot_play() {
    assert_eq!(AnimationClip::new(Vec::<u32>::new(), 10.0).cell_at(1.0), None);
    for fps in [0.0, -2.0, f32::NAN, f32::INFINITY] {
        assert_eq!(AnimationClip::new(vec![1, 2], fps).cell_at(1.0), None, "fps {fps}");
    }
}

#[test]
fn test_cell_at_agrees_with_a_component_played_for_the_same_time() {
    for (clip, name) in [("hurt", "one-shot"), ("walk", "looping")] {
        for elapsed in [0.05, 0.15, 0.27, 0.43, 1.18] {
            let mut animation = animation();
            assert!(animation.play(clip));
            animation.update(elapsed);
            let expected = animation.active_clip().unwrap().frame_indices[animation.current_frame];
            let by_time = animation.active_clip().unwrap().cell_at(elapsed);
            assert_eq!(by_time, Some(expected), "{name} at {elapsed}s");
        }
    }
}

#[test]
fn test_is_finished_is_true_only_for_a_one_shot_clip_that_reached_its_last_frame() {
    let mut animation = animation();
    assert!(!animation.is_finished(), "no clip selected is never finished");

    assert!(animation.play("hurt"));
    assert!(!animation.is_finished(), "a clip that just started has not ended");
    animation.update(0.1);
    assert_eq!(animation.current_frame, 1, "one of three frames in");
    assert!(!animation.is_finished(), "mid-clip is not finished");
    assert!(animation.playing);

    // Showing the last frame is not the end of the clip: the update that
    // would advance past it is the one that stops it.
    animation.update(0.1);
    assert_eq!(animation.current_frame, 2, "the last frame is showing");
    assert!(animation.playing);
    assert!(!animation.is_finished());

    animation.update(0.1);
    assert_eq!(animation.current_frame, 2, "held on the last frame");
    assert!(!animation.playing);
    assert!(animation.is_finished());
    animation.update(1.0);
    assert!(animation.is_finished(), "a finished clip stays finished");

    // A looping clip runs on the same frames and never finishes.
    assert!(animation.play("walk"));
    for _ in 0..40 {
        animation.update(0.1);
    }
    assert!(animation.playing);
    assert!(!animation.is_finished());

    // A paused clip is not finished, and neither is one with no clip.
    animation.pause();
    assert!(!animation.is_finished());
    animation.stop();
    assert!(!animation.is_finished());
}

#[test]
fn test_a_one_shot_paused_on_its_last_frame_is_not_finished() {
    // A freeze-frame on the last frame is a pause, not the clip's end: the
    // clip machine must not act on it. Resuming lets the end arrive.
    let mut animation = animation();
    assert!(animation.play("hurt"));
    animation.update(0.1);
    animation.update(0.1);
    assert_eq!(animation.current_frame, 2, "the last frame is showing");
    animation.pause();
    assert!(!animation.playing);
    assert!(!animation.is_finished(), "paused on the last frame is not finished");

    animation.resume();
    animation.update(0.1);
    assert!(animation.is_finished(), "the end arrives once playback resumes");
}

#[test]
fn test_re_asserting_a_finished_clip_restarts_it_so_is_finished_comes_first() {
    // The ordering trap a state machine has to respect: `ensure_playing`
    // of the finished clip's own name starts it over, so the completion is
    // only observable if it is read before the clip is re-asserted.
    let mut animation = animation();
    assert!(animation.play("hurt"));
    for _ in 0..4 {
        animation.update(0.1);
    }
    assert!(animation.is_finished());

    let restarted = animation.ensure_playing("hurt");
    assert!(restarted);
    assert_eq!(animation.current_frame, 0, "the same name restarts from the top");
    assert!(!animation.is_finished());
}

#[test]
fn test_set_sprites_visible_toggles_only_entities_that_carry_a_sprite() -> Result<(), crate::EcsError> {
    // The editor hides scene UI outside Play through this; an entity
    // without a Sprite in the list must be skipped, not panic.
    let mut world = crate::World::new();
    let drawn = world.create_entity();
    world.add_component(&drawn, Sprite::new(0))?;
    let bare = world.create_entity();

    set_sprites_visible(&mut world, [drawn, bare], false);
    assert!(!world.get::<Sprite>(drawn).expect("sprite").visible);

    set_sprites_visible(&mut world, [drawn, bare], true);
    assert!(world.get::<Sprite>(drawn).expect("sprite").visible);
    assert!(world.get::<Sprite>(bare).is_none(), "no sprite is ever created");
    Ok(())
}
