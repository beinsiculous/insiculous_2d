// The match label, the winning threshold, and the restart the label offers.
//
// @param winning_score: i32 = 7
// @param merge_seats: bool = true

fn update(me, view, params, cmd, dt) {
    // The one editable threshold, clamped to at least one: a nonpositive edit
    // would otherwise declare a winner at 0:0 and restart into the same
    // declaration. The Ball reads this published value, never the raw parameter.
    let winning_score = max(params.winning_score, 1);
    cmd.set_blackboard_int("winning_score", winning_score);

    let left = view.blackboard_int("left_score", 0);
    let right = view.blackboard_int("right_score", 0);

    if view.blackboard_bool("game_over", false) {
        let pressed = if params.merge_seats { view.solo_just_activated("action1") } else {
            view.just_activated(0, "action1") || view.just_activated(1, "action1")
        };
        if pressed {
            reset_match(me, view, cmd);
        }
        return;
    }

    if left >= winning_score {
        declare_winner(me, cmd, "LEFT WINS — Action1 to restart");
    } else if right >= winning_score {
        declare_winner(me, cmd, "RIGHT WINS — Action1 to restart");
    } else {
        cmd.set_label_text(me, `${left} : ${right}`);
    }
}

// A live threshold edit can leave the Ball's early phase in this frame reading
// the previous published value and launching; the reset cancels that rally too.
fn declare_winner(me, cmd, label) {
    cmd.set_label_text(me, label);
    cmd.set_blackboard_bool("game_over", true);
    cmd.reset_body("Ball", vec2(0.0, 0.0));
    cmd.set_clip_state("Ball", "idle");
    cmd.set_blackboard_bool("serving", true);
}

fn reset_match(me, view, cmd) {
    cmd.set_blackboard_int("left_score", 0);
    cmd.set_blackboard_int("right_score", 0);
    cmd.set_blackboard_bool("game_over", false);
    cmd.set_blackboard_bool("serving", true);
    cmd.set_blackboard_str("last_scorer", "right");

    cmd.reset_body("Ball", vec2(0.0, 0.0));
    cmd.set_clip_state("Ball", "idle");

    // Both tongs go back to an open jaw in the facing each stands in.
    let left_facing = view.blackboard_str("left_facing", "up");
    let right_facing = view.blackboard_str("right_facing", "down");
    cmd.set_clip_state("Left Tong", "open_" + left_facing);
    cmd.set_clip_state("Right Tong", "open_" + right_facing);
    cmd.set_blackboard_str("left_jaw", "open");
    cmd.set_blackboard_str("right_jaw", "open");

    // A pending target from the last rally is not carried into the next.
    let left_y = view.position("Left Tong").y;
    let right_y = view.position("Right Tong").y;
    cmd.set_blackboard_float("left_target_y", left_y);
    cmd.set_blackboard_float("left_body_y", left_y);
    cmd.set_blackboard_float("right_target_y", right_y);
    cmd.set_blackboard_float("right_body_y", right_y);

    cmd.set_label_text(me, "0 : 0");
}
