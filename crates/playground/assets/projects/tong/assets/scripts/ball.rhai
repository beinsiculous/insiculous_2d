// The meatball: serving and the speed the rally keeps.
//
// Serving runs before the physics step so the launch is in the step's contacts;
// speed maintenance runs after it, on the velocity the step left.
//
// @param speed: f32 = 250.0
// @param max_vertical: f32 = 500.0
// @param merge_seats: bool = true

fn early_update(me, view, params, cmd, dt) {
    let serving = view.blackboard_bool("serving", true);
    let game_over = view.blackboard_bool("game_over", false);
    // The winning goal and the scoreboard's game_over land in different frames:
    // update hooks share one snapshot, so a press in that gap must not launch
    // another rally. The scoreboard owns the threshold; the default keeps the
    // rule right before its first update.
    let winning_score = view.blackboard_int("winning_score", 7);
    let decided = view.blackboard_int("left_score", 0) >= winning_score
        || view.blackboard_int("right_score", 0) >= winning_score;
    let pressed = if params.merge_seats { view.solo_just_activated("action1") } else {
        view.just_activated(0, "action1") || view.just_activated(1, "action1")
    };

    if pressed && serving && !game_over && !decided {
        let last_scorer = view.blackboard_str("last_scorer", "right");
        let direction_x = if last_scorer == "left" { -1.0 } else { 1.0 };
        // The frame counter spreads the serve's vertical angle; the horizontal
        // speed stays the parameter's.
        let hash = (view.frame * 2654435761) % 4294967296;
        let spread = (hash >> 16).to_float() / 65535.0;
        let direction = vec2(direction_x, spread * 1.2 - 0.6).normalize();
        cmd.set_velocity(me, direction * params.speed);
        cmd.set_blackboard_bool("serving", false);
    }
}

fn update(me, view, params, cmd, dt) {
    if view.blackboard_bool("serving", true) {
        return;
    }

    let velocity = me.velocity;
    if velocity.x.abs() < 0.1 {
        return;
    }

    // Pin the horizontal speed so restitution noise never slows the rally, and
    // clamp the vertical one so it never becomes a stalemate.
    let fixed_x = velocity.x.sign() * params.speed;
    let vertical = max(min(velocity.y, params.max_vertical), -params.max_vertical);
    let wanted = vec2(fixed_x, vertical);

    if (wanted - velocity).length() > 1.0 {
        cmd.set_velocity(me, wanted);
    }
}
