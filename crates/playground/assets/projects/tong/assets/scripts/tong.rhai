// One tong, either side: movement, the sticky jaw and facing, and the collider
// the drawn frame wears. Runs before the physics step, so the pose it writes is
// the one the step collides with.
//
// The jaw is the player's: toward the court asks closed, away asks open, and a
// stick inside the dead zone holds the last intent. The CPU (medium) reads the
// ball's flight instead. Both move only from a resting jaw, so a chomp that has
// started plays out.
//
// @param side: str = "left"
// @param player: i32 = 0
// @param ai: bool = false
// @param merge_seats: bool = true
// @param x: f32 = -350.0
// @param speed: f32 = 450.0
// @param ai_speed: f32 = 255.0
// @param ai_dead_zone: f32 = 2.0
// @param max_y: f32 = 241.0
// @param target: entity = "Ball"

fn base_clip(state) {
    if state.ends_with("_up") {
        return state.sub_string(0, state.len - 3);
    }
    if state.ends_with("_down") {
        return state.sub_string(0, state.len - 5);
    }
    return "";
}

fn facing_of(state, held) {
    if state.ends_with("_up") {
        return "up";
    }
    if state.ends_with("_down") {
        return "down";
    }
    return held;
}

fn human_jaw(side, axis_x, held) {
    let toward_court = if side == "left" { axis_x } else { -axis_x };
    if toward_court > 0.5 {
        return "closed";
    }
    if toward_court < -0.5 {
        return "open";
    }
    return held;
}

fn human_facing(axis_y) {
    if axis_y > 0.5 {
        return "up";
    }
    if axis_y < -0.5 {
        return "down";
    }
    return "";
}

fn cpu_facing(ball_offset_y) {
    if ball_offset_y > 39.0 {
        return "up";
    }
    if ball_offset_y < -39.0 {
        return "down";
    }
    return "";
}

fn cpu_jaw(side, ball_x, ball_vx, held) {
    if !ball_x.is_finite() || !ball_vx.is_finite() || ball_vx == 0.0 {
        return held;
    }
    let face = if side == "left" { -339.0 } else { 339.0 };
    let arriving = if side == "left" { ball_vx < 0.0 } else { ball_vx > 0.0 };
    let time_to_face = (face - ball_x).abs() / ball_vx.abs();
    if arriving {
        if time_to_face <= 0.45 {
            return "closed";
        }
        return "open";
    }
    // Out and back: the far tong's face, then the whole court to this one.
    let far_face = -face;
    let return_distance = (far_face - ball_x).abs() + (far_face - face).abs();
    if return_distance / ball_vx.abs() > 1.05 {
        return "open";
    }
    return "closed";
}

fn pose_frames(base) {
    if base == "open" {
        return ["Open", "Open"];
    }
    if base == "closing" {
        return ["Wide", "Narrow", "Closed"];
    }
    if base == "closed" {
        return ["Closed", "Closed"];
    }
    if base == "opening" {
        return ["Narrow", "Wide", "Open"];
    }
    if base == "scored_on" {
        return ["Twitch", "Narrow", "Twitch", "Narrow"];
    }
    return [];
}

fn tip_x(pose) {
    if pose == "Open" {
        return 17.5;
    }
    if pose == "Wide" {
        return 14.5;
    }
    if pose == "Narrow" {
        return 10.5;
    }
    return 7.5;
}

fn pose_capsules(pose, facing) {
    if pose == "Closed" {
        return [[vec2(0.0, -28.0), vec2(0.0, 28.0), 11.0]];
    }
    let direction = if facing == "down" { -1.0 } else { 1.0 };
    let hinge = vec2(0.0, -33.5 * direction);
    let x = tip_x(pose);
    let tip_y = 27.5 * direction;
    let pad_inner_y = 26.5 * direction;
    let pad_outer_y = 33.5 * direction;
    return [
        [hinge, vec2(x, tip_y), 3.5],
        [vec2(x, pad_inner_y), vec2(x, pad_outer_y), 5.5],
        [hinge, vec2(-x, tip_y), 3.5],
        [vec2(-x, pad_inner_y), vec2(-x, pad_outer_y), 5.5],
    ];
}

fn dress_collider(me, view, cmd) {
    let clip = view.current_clip(me);
    if clip == "" {
        return;
    }
    let frame = view.current_clip_frame(me);
    if frame == () {
        return;
    }
    let frames = pose_frames(base_clip(clip));
    if frame < 0 || frame >= frames.len {
        return;
    }
    let facing = if clip.ends_with("_down") { "down" } else { "up" };
    cmd.set_capsule_collider(me, pose_capsules(frames[frame], facing));
}

fn early_update(me, view, params, cmd, dt) {
    let side = params.side;
    let prefix = if side == "left" { "left_" } else { "right_" };
    let jaw_key = prefix + "jaw";
    let facing_key = prefix + "facing";
    let target_key = prefix + "target_y";
    let body_key = prefix + "body_y";

    let body_y = me.position.y;
    let held_facing = view.blackboard_str(facing_key, if side == "left" { "up" } else { "down" });

    let other_player = if params.player == 0 { 1 } else { 0 };
    // The lone single-player human hears both seats; a tong with its own seat
    // reads only that player.
    let axis_x = if params.merge_seats {
        view.move_x(params.player) + view.move_x(other_player)
    } else {
        view.move_x(params.player)
    };
    let axis_y = if params.merge_seats {
        view.move_y(params.player) + view.move_y(other_player)
    } else {
        view.move_y(params.player)
    };
    let axis_y_clamped = max(min(axis_y, 1.0), -1.0);

    let dy = if params.ai {
        let ball_y = view.position(params.target).y;
        let difference = ball_y - body_y;
        if difference.abs() > params.ai_dead_zone {
            difference.sign() * params.ai_speed
        } else {
            0.0
        }
    } else {
        axis_y_clamped * params.speed
    };

    // A fixed step may not consume every target the script writes; carry the
    // pending target until the body moves, and adopt an external move when it has.
    let stored_target = view.blackboard_float(target_key, body_y);
    let stored_body = view.blackboard_float(body_key, body_y);
    let target_y = if body_y == stored_body { stored_target } else { body_y };
    let new_y = max(min(target_y + dy * dt, params.max_y), -params.max_y);
    cmd.set_kinematic_target(me, vec2(params.x, new_y));
    cmd.set_blackboard_float(target_key, new_y);
    cmd.set_blackboard_float(body_key, body_y);

    let state = view.clip_state(me);
    let base = base_clip(state);
    let current_facing = facing_of(state, held_facing);
    if base == "open" || base == "closed" {
        // A tong with no recorded intent yet holds the jaw it rests at.
        let held_jaw = view.blackboard_str(jaw_key, base);
        let ball_x = view.position(params.target).x;
        let ball_vx = view.velocity(params.target).x;
        let ball_offset_y = view.position(params.target).y - body_y;
        let asked_jaw = if params.ai {
            cpu_jaw(side, ball_x, ball_vx, held_jaw)
        } else {
            human_jaw(side, axis_x, held_jaw)
        };
        let asked_facing = if params.ai {
            cpu_facing(ball_offset_y)
        } else {
            human_facing(axis_y_clamped)
        };
        let facing = if asked_facing == "" { current_facing } else { asked_facing };
        let target_state = if base == "open" && asked_jaw == "closed" {
            "closing_" + facing
        } else if base == "closed" && asked_jaw == "open" {
            "opening_" + facing
        } else {
            base + "_" + facing
        };
        cmd.set_clip_state(me, target_state);
        cmd.set_blackboard_str(jaw_key, asked_jaw);
        cmd.set_blackboard_str(facing_key, facing);
    }

    dress_collider(me, view, cmd);
}
