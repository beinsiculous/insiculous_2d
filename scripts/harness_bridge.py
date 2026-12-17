"""Launch the same bridge embedded by native development builds."""
from pathlib import Path
import runpy

if __name__ == "__main__":
    runpy.run_path(str(Path(__file__).resolve().parents[1] /
                       "crates/engine_core/src/game/harness/harness_bridge.py"), run_name="__main__")
