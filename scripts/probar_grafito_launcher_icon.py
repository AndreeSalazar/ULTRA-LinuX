"""Exercise launcher artwork and Steam preflight without GTK or a live session."""
import ast
import xml.etree.ElementTree as ET
from pathlib import Path
from types import SimpleNamespace as NS
p=Path(__file__).resolve().parents[1]/"src/compositor-rust/wayland-lab/native-editor.py"
code=ast.parse(p.read_text(encoding="utf8"))
selected=[n for n in code.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=="APP_ICONS" for t in n.targets) or isinstance(n,ast.FunctionDef) and n.name in {"native_launcher_glyph","launcher_icon","steam_unavailable","earth_svg","display_svg","setting_sample"}]
class MissingDesktop:
 @staticmethod
 def new(_):raise TypeError("constructor returned NULL")
class Loader:
 def write(self,data):self.svg=ET.fromstring(data)
 def close(self):pass
 def get_pixbuf(self):return self.svg
class Gtk:
 IconTheme=NS(get_default=lambda:object())
 Image=NS(new_from_pixbuf=lambda svg:NS(svg=svg,set_size_request=lambda w,h:None))
class Gi:
 @staticmethod
 def require_version(*_):raise ValueError("GioUnix absent")
ns={"Gtk":Gtk,"Gio":NS(DesktopAppInfo=MissingDesktop),"GLib":NS(Error=RuntimeError),"gi":Gi()}
ns["GdkPixbuf"]=NS(PixbufLoader=NS(new_with_type=lambda _:Loader()))
exec(compile(ast.Module(body=selected,type_ignores=[]),str(p),"exec"),ns)
icons=[ns["launcher_icon"](i).svg for i in (2,0x41,0x65,0x62,0x63,0xff)]
assert all(i.attrib["viewBox"]=="0 0 40 40" for i in icons)
assert len({i.find("{http://www.w3.org/2000/svg}path").attrib["d"] for i in icons})==len(icons)
print("GRAFITO_LAUNCHER_MISSING_DESKTOP_ICON_PASS")
assert ET.tostring(ns["launcher_icon"](5).svg)==ET.tostring(ET.fromstring(ns["earth_svg"]()))
for ratio in (0, .5, 16/9, 32/9, 9):
 assert ET.fromstring(ns["display_svg"](ratio)).attrib["width"]=="250"
samples=[ns["setting_sample"](key) for key in ("nacar","onix","eclipse","fluent","0","1","2","3","4")]
assert len(set(samples))==9
for sample in samples:ET.fromstring(sample)
print("GRAFITO_EARTH_AND_SETTINGS_ART_PASS")

installed=set()
executable=set()
env={"GRAFITO_XWAYLAND_BUILT":"0"}
ns["os"]=NS(environ=env,X_OK=1,access=lambda path,mode:path in executable)
ns["Path"]=lambda path:NS(is_file=lambda:path in installed)
reason=ns["steam_unavailable"]
assert "sin XWayland" in reason()
env["GRAFITO_XWAYLAND_BUILT"]="1"
for path,label in (("/usr/bin/Xwayland","XWayland"),("/usr/local/bin/steam","ULTRA"),("/usr/bin/steam","Steam")):
 assert label in reason()
 installed.add(path)
 assert label in reason()
 executable.add(path)
assert not reason()
print("GRAFITO_STEAM_PREFLIGHT_PASS")
