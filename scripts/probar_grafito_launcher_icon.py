"""Exercise missing .desktop entry fallback with stubbed GI; run without GTK."""
import ast
from pathlib import Path
from types import SimpleNamespace as NS
p=Path(__file__).resolve().parents[1]/"src/compositor-rust/wayland-lab/native-editor.py"
code=ast.parse(p.read_text(encoding="utf8"))
selected=[n for n in code.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=="APP_ICONS" for t in n.targets) or isinstance(n,ast.FunctionDef) and n.name=="launcher_icon"]
class MissingDesktop:
 @staticmethod
 def new(_):raise TypeError("constructor returned NULL")
class Theme:
 def has_icon(self,_):return True
class Gtk:
 IconTheme=NS(get_default=lambda:Theme())
 IconSize=NS(LARGE_TOOLBAR=1)
 Image=NS(new_from_icon_name=lambda name,size:name)
class Gi:
 @staticmethod
 def require_version(*_):raise ValueError("GioUnix absent")
ns={"Gtk":Gtk,"Gio":NS(DesktopAppInfo=MissingDesktop),"GLib":NS(Error=RuntimeError),"gi":Gi()}
exec(compile(ast.Module(body=selected,type_ignores=[]),str(p),"exec"),ns)
assert ns["launcher_icon"](2)=="system-file-manager"
assert ns["launcher_icon"](0x41)=="applications-games"
assert ns["launcher_icon"](0xff) is None
print("GRAFITO_LAUNCHER_MISSING_DESKTOP_ICON_PASS")
