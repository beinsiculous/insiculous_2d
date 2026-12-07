// A goal sensor: the point, the conceding tong's angry pose, and its grill's flare.
// The meatball is kept and reset to the centre for the next serve.
//
// @param side: str = "left"

fn update(me, view, params, cmd, dt) {
    if !view.has_collision_started(me, "Ball") {
        return;
    }

    if params.side == "left" {
        cmd.set_blackboard_int("right_score", view.blackboard_int("right_score", 0) + 1);
        cmd.set_blackboard_str("last_scorer", "right");
    } else {
        cmd.set_blackboard_int("left_score", view.blackboard_int("left_score", 0) + 1);
        cmd.set_blackboard_str("last_scorer", "left");
    }

    cmd.reset_body("Ball", vec2(0.0, 0.0));
    cmd.set_clip_state("Ball", "idle");
    cmd.set_blackboard_bool("serving", true);

    // Both jaws are released by a goal, while the facings are left alone.
    cmd.set_blackboard_str("left_jaw", "open");
    cmd.set_blackboard_str("right_jaw", "open");

    // The side that conceded wears the reaction, in the facing it stands in.
    let tong = if params.side == "left" { "Left Tong" } else { "Right Tong" };
    let grill = if params.side == "left" { "Left Grill" } else { "Right Grill" };
    let facing_key = if params.side == "left" { "left_facing" } else { "right_facing" };
    let default_facing = if params.side == "left" { "up" } else { "down" };
    let facing = view.blackboard_str(facing_key, default_facing);

    cmd.set_clip_state(tong, "scored_on_" + facing);
    cmd.set_clip_state(grill, "score");
}
