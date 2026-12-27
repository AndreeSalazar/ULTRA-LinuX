#!/usr/bin/env python3
"""Generate a deterministic Spanish emoji catalogue from fixed CLDR 48 data."""
import hashlib, json, pathlib, re, unicodedata, urllib.request
from xml.etree import ElementTree as ET
from obtener_fuentes_ultra import fetch
ROOT=pathlib.Path(__file__).resolve().parents[1]
BASE="https://raw.githubusercontent.com/unicode-org/cldr/acd6d88ae493633240e19a87a721076a8a75c310/"
FILES={
"common/annotations/es.xml":"bec8c849505eaed6a703b2b4d982a0e3884ec424",
"common/annotationsDerived/es.xml":"52d475849cbe9ea3883ad5bdfe8f9dbcfdde5ed7",
"tools/cldr-code/src/main/resources/org/unicode/cldr/util/data/emoji/emoji-test.txt":"c0bada0f0e1e05eda345652bd01af16750a54297",
"LICENSE":"861b74f3c812088755fd185d964e82a244503bbd"}
def clean(s):
    return " ".join(s.split())
def key(s):
    return s.replace("\ufe0f","")
def build(raw):
    names={}; tags={}
    for xml in list(raw.values())[:2]:
        for row in ET.fromstring(xml).findall(".//annotation"):
            cp=key(row.get("cp","")); value=clean(row.text or "")
            if not cp or not value or value in ("↑↑↑","∅∅∅"):continue
            (names if row.get("type")=="tts" else tags)[cp]=value
    result=[]; seen=set(); group=""
    data=raw[list(FILES)[2]].decode()
    assert re.search(r"^# Version: 17\.0\s*$",data,re.M)
    for line in data.splitlines():
        if line.startswith("# group: "):group=line[9:].strip()
        if ";" not in line or "#" not in line or line.startswith("#"):continue
        left,right=line.split("#",1); codes,status=left.split(";",1)
        if status.strip()!="fully-qualified":continue
        emoji="".join(chr(int(c,16)) for c in codes.split())
        if emoji in seen:raise ValueError("duplicate emoji")
        seen.add(emoji)
        m=re.match(r"\s*\S+\s+E[\d.]+\s+(.+)",right)
        if not m:raise ValueError("unexpected Unicode entry")
        english=clean(m[1]);es=names.get(key(emoji),english);kw=tags.get(key(emoji),"")
        label=clean(f"{es} | {kw} | {english} | {group}")
        folded="".join(c for c in unicodedata.normalize("NFD",label) if unicodedata.category(c)!="Mn")
        if folded!=label:label+=" | "+folded
        if "\t" in emoji or "\n" in emoji or not emoji or len(label)>1000:raise ValueError("unsafe row")
        result.append(f"{emoji}\t{label}")
    # Plain Unicode characters common in office, coding and math (not emoji aliases).
    for char,label in [("©","copyright derechos de autor"),("®","marca registrada"),("™","marca comercial"),("€","euro"),("£","libra"),("¥","yen"),("°","grado"),("±","más menos"),("×","multiplicación"),("÷","división"),("≈","aproximadamente"),("≠","distinto"),("≤","menor igual"),("≥","mayor igual"),("∞","infinito"),("π","pi"),("√","raíz cuadrada"),("∑","sumatoria"),("∫","integral"),("←","flecha izquierda"),("→","flecha derecha"),("↑","flecha arriba"),("↓","flecha abajo"),("•","viñeta"),("✓","marca de verificación"),("—","raya larga"),("…","puntos suspensivos"),("§","sección"),("ₛ","subíndice s"),("²","cuadrado"),("³","cubo"),("½","medio"),("¼","cuarto"),("¾","tres cuartos")]:
        if char not in seen:result.append(f"{char}\t{label} | símbolo")
    assert 3900 <= len(result) <= 4200,len(result)
    return "\n".join(result)+"\n",len(seen),sum(key(x) in names for x in seen)
def main():
    raw={p:fetch(BASE+p,h) for p,h in FILES.items()}
    text,total,translated=build(raw)
    dest=ROOT/"src/rootfs/emoji-rust"
    (dest/"catalogo.tsv").write_bytes(text.encode("utf-8"))
    (dest/"LICENSE-UNICODE.txt").write_bytes(raw["LICENSE"])
    (dest/"sources.json").write_text(json.dumps({p:{"source":BASE+p,"git_blob":FILES[p],"sha256":hashlib.sha256(b).hexdigest()} for p,b in raw.items()},indent=2)+"\n")
    print("CATALOG_PASS",total,"Spanish",translated,"rows",len(text.splitlines()),"bytes",len(text.encode()))
if __name__=="__main__":main()
