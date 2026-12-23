#!/usr/bin/env python3
"""Offline example. Ask for 'right' to propose a 40-unit move."""
import json
import sys


# Matches the supervisor in crates/engine_core/src/game/harness/scene/invoke.py.
REPLY_LIMIT_BYTES = 32768


def encode_reply(response):
    return (json.dumps(response, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")


def scene_list(scene):
    names = [json.dumps(item["name"], ensure_ascii=False) for item in scene["entities"]]
    partial = scene["truncated"]
    while True:
        suffix = " (partial list)" if partial else ""
        reply = f'{scene["entity_count"]} entities{suffix}. {", ".join(names)} Try create.'
        response = {"version": 1, "reply": reply}
        if len(encode_reply(response)) <= REPLY_LIMIT_BYTES:
            return response
        names.pop()
        partial = True


def respond(request):
    if request["version"] != 1:
        raise ValueError("Unsupported version")
    target = request.get("selection")
    response = {"version": 1, "reply": "Select one entity in a saved scene."}
    message = request["message"].strip()
    create = {"kind": "create_sprite", "name": "Star", "position": [50, 50]}
    scene = request.get("scene")
    if "scene" in request:
        if scene is None:
            response["reply"] = "Open or save a scene in Edit mode."
        elif message.lower() == "create":
            response.update(reply="Review the new root sprite.", edit=create)
        else:
            return scene_list(scene)
    elif target:
        entity = target["entity"]
        transform = entity["components"].get("Transform2D")
        examples = {
            "scale": {"kind": "scale", "scale": [2, 2]},
            "rotate": {"kind": "rotate", "radians": 1.5707963},
            "hide": {"kind": "visibility", "visible": False},
            "show": {"kind": "visibility", "visible": True},
            "create": create,
            "tint": {"kind": "tint", "color": [1, 0.5, 0.25, 1]},
            "depth": {"kind": "depth", "depth": 0.75},
            "delete": {"kind": "delete"},
        }
        response["reply"] = f"Selected {entity['display']}. Try right, scale, rotate, rename NAME, hide, show, tint, depth, create or delete."
        if message.lower() in examples:
            response["edit"] = examples[message.lower()]
        elif message.lower().startswith("rename "):
            response["edit"] = {"kind": "rename", "name": message[7:].strip()}
        if "edit" in response:
            response["reply"] = "Review the proposed edit."
        if transform and message.lower() == "right":
            horizontal, vertical = transform["position"]
            response["position"] = [horizontal + 40, vertical]
            response["reply"] = "Review the proposed position."
    return response


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_reply(respond(json.load(sys.stdin))))
