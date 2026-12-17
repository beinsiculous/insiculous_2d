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
        response["reply"] = f"Selected {entity['display']}. Type right to move 40 units."
        if transform and request["message"].strip().lower() == "right":
            horizontal, vertical = transform["position"]
            response["position"] = [horizontal + 40, vertical]
            response["reply"] = "Review the proposed position."
    return response


if __name__ == "__main__":
    print(json.dumps(respond(json.load(sys.stdin)), allow_nan=False))
