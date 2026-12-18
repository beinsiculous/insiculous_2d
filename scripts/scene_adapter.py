#!/usr/bin/env python3
"""Offline example. Ask for 'right' to propose a 40-unit move."""
import json
import sys


def respond(request):
    if request["version"] != 1:
        raise ValueError("Unsupported version")
    target = request.get("selection")
    response = {"version": 1, "reply": "Select one entity in a saved scene."}
    if target:
        entity = target["entity"]
        transform = entity["components"].get("Transform2D")
        message = request["message"].strip()
        examples = {
            "scale": {"kind": "scale", "scale": [2, 2]},
            "rotate": {"kind": "rotate", "radians": 1.5707963},
            "hide": {"kind": "visibility", "visible": False},
            "show": {"kind": "visibility", "visible": True},
            "create": {"kind": "create_sprite", "name": "Star", "position": [50, 50]},
            "delete": {"kind": "delete"},
        }
        response["reply"] = f"Selected {entity['display']}. Try right, scale, rotate, rename NAME, hide, show, create or delete."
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
    print(json.dumps(respond(json.load(sys.stdin)), allow_nan=False))
