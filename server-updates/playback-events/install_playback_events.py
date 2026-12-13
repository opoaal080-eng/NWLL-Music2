"""Install the playback event adapter without modifying existing routes."""
import argparse
import ast
import datetime
import os
from pathlib import Path
import shutil

MARKER = "# Nightwell authenticated playback SSE"
HOOK = MARKER + "\nfrom playback_events import install as _nw_install_playback_events\n_nw_install_playback_events(app)\n"

def patch(source):
    if MARKER in source:
        return source
    tree = ast.parse(source, filename="app.py")
    if not any(isinstance(n, ast.Assign) and any(isinstance(t, ast.Name) and t.id == "app" for t in n.targets)
               or isinstance(n, ast.AnnAssign) and isinstance(n.target, ast.Name) and n.target.id == "app"
               for n in tree.body):
        raise RuntimeError("FastAPI app assignment not found; no files changed")
    if "/api/playback/state" not in source:
        raise RuntimeError("Existing playback route not found; send current app.py for integration")
    if "/api/playback/events" in source:
        raise RuntimeError("Existing SSE endpoint needs manual review")
    insert = next((n.lineno - 1 for n in tree.body if isinstance(n, ast.If)
                   and isinstance(n.test, ast.Compare) and isinstance(n.test.left, ast.Name)
                   and n.test.left.id == "__name__"), len(source.splitlines()))
    lines = source.splitlines(keepends=True)
    revised = "".join(lines[:insert]).rstrip() + "\n\n" + HOOK + "\n" + "".join(lines[insert:])
    ast.parse(revised)
    return revised

def install(target, check=False):
    target = Path(target).expanduser().resolve()
    app = target / "app.py"
    dest = target / "playback_events.py"
    module = Path(__file__).with_name("playback_events.py")
    if not app.is_file() or app.is_symlink() or dest.is_symlink():
        raise RuntimeError("Expected regular app.py and module destination")
    original = app.read_text("utf-8-sig")
    revised = patch(original)
    if check:
        return "Source compatibility check passed. Run server tests and restart after installation."
    if revised == original and dest.is_file() and dest.read_bytes() == module.read_bytes():
        return "Already installed"
    backup = target / "backups" / ("playback-events-" + datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%d-%H%M%S-%f"))
    backup.mkdir(parents=True, exist_ok=False)
    shutil.copy2(app, backup / app.name)
    if dest.exists():
        shutil.copy2(dest, backup / dest.name)
    tmp_app = target / "app.py.sse.tmp"
    tmp_mod = target / "playback_events.py.sse.tmp"
    try:
        tmp_app.write_text(revised, encoding="utf-8")
        shutil.copy2(module, tmp_mod)
        os.replace(tmp_mod, dest)
        os.replace(tmp_app, app)
    except Exception:
        shutil.copy2(backup / app.name, app)
        if (backup / dest.name).exists():
            shutil.copy2(backup / dest.name, dest)
        else:
            dest.unlink(missing_ok=True)
        raise
    finally:
        tmp_app.unlink(missing_ok=True)
        tmp_mod.unlink(missing_ok=True)
    return "Installed; restart server normally. Backup: " + str(backup)

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    print(install(args.target, args.check))
