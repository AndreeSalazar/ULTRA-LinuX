#!/usr/bin/env python3
"""Verify actual font parsing and fontconfig selection in a disposable stage."""
import os,pathlib,subprocess
from fontTools.ttLib import TTFont
stage=pathlib.Path("/tmp/ultra-font-stage")
fonts=sorted((stage/"usr/share/fonts/ultra").rglob("*.ttf"))
assert len(fonts)==8
for path in fonts:
    with TTFont(path) as f:
        cmap=f.getBestCmap()
        assert cmap and len(cmap)>100
        if path.name=="NotoColorEmoji.ttf":
            assert {"CBDT","CBLC","GSUB"}.issubset(f.keys())
            assert all(cp in cmap for cp in (0x1F600,0x2764,0x1F44D,0x1F469,0x1F4BB,0x1F1F5,0x1F1EA))
        elif "Symbols2" in path.name:
            assert 0x2801 in cmap
        else:
            assert all(ord(c) in cmap for c in "España Perú ¡Hola! €")
    print("FONT_PARSE_PASS",path.name,len(cmap),flush=True)
config=stage/"fonts.conf"
config.write_text(f"""<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig><dir>{stage}/usr/share/fonts/ultra</dir>
<cachedir>{stage}/cache</cachedir></fontconfig>""")
env=dict(os.environ,FONTCONFIG_FILE=str(config))
for family,char in (("Noto Color Emoji","1f600"),("Noto Sans Symbols 2","2801"),("JetBrains Mono","f1"),("Arimo","20ac"),("Noto Serif","f1")):
    match=subprocess.check_output(["fc-match","-f","%{file}\n",f"{family}:charset={char}"],env=env,text=True).strip()
    assert str(stage) in match and pathlib.Path(match).is_file(),match
    actual=subprocess.check_output(["fc-scan","-f","%{family}\n",match],env=env,text=True)
    assert family in actual,(family,actual)
    print("FONTCONFIG_MATCH_PASS",family,char,pathlib.Path(match).name,flush=True)
print("ULTRA_FONT_STAGE_PASS")
