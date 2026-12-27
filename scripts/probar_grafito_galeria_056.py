#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Real Grafito GTK client atlas gallery over anonymous socketpair.
No display server listener, host input, GPU, real disk, or changes to the source tree.
Run on a Linux lab with Rust, GTK3 and Python GI; output images are client atlas, not KMS.
"""
import argparse, json, os, subprocess, shutil
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]

def patch_native(p,harness):
    s=p.read_text(encoding="utf8")
    edits=[
      ("    listener: ListeningSocket,","    listener: Option<ListeningSocket>,"),
      ("    pub fn new_with_mode(runtime:&Path,width:u32,height:u32,refresh:i32)->Result<Self>{",
       "    pub fn new_with_mode(runtime:&Path,width:u32,height:u32,refresh:i32)->Result<Self>{\n        Self::new_inner(runtime,width,height,refresh,true)\n    }\n    fn new_inner(runtime:&Path,width:u32,height:u32,refresh:i32,listen:bool)->Result<Self>{"),
      ('let listener = ListeningSocket::bind_absolute(runtime.join("grafito-live"))?;',
       'let listener = if listen {Some(ListeningSocket::bind_absolute(runtime.join("grafito-live"))?)} else {None};'),
      ('println!("GRAFITO_NATIVE_WAYLAND_READY socket=grafito-live scope=wl_shm");',
       'println!("GRAFITO_NATIVE_WAYLAND_READY scope={}",if listen{"wl_shm_listener"}else{"preconnected_shm"});'),
      ("let mut fds:[PollFd<'a>;96]=core::array::from_fn(|_|PollFd::new(&self.listener,PollFlags::empty()));",
       "let mut fds:[PollFd<'a>;96]=core::array::from_fn(|_|PollFd::new(&self.display,PollFlags::empty()));"),
      ("push(PollFd::new(&self.listener,PollFlags::IN))?;",
       "if let Some(listener)=&self.listener{push(PollFd::new(listener,PollFlags::IN))?;}"),
      ("        for _ in 0..8 {\n            let Some(stream) = self.listener.accept()? else {",
       "        if let Some(listener)=&self.listener{for _ in 0..8 {\n            let Some(stream) = listener.accept()? else {"),
      ("            self.display.handle().insert_client(stream, data)?;\n        }\n        self.display.dispatch_clients",
       "            self.display.handle().insert_client(stream, data)?;\n        }}\n        self.display.dispatch_clients"),
    ]
    for a,b in edits:
        if s.count(a)!=1:raise RuntimeError("gallery transport needs review: "+a[:60])
        s=s.replace(a,b,1)
    p.write_text(s+"\n"+harness,encoding="utf8",newline="\n")

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--output",required=True,type=Path)
    ap.add_argument("--source",type=Path,default=ROOT/"src/compositor-rust")
    ap.add_argument("--style",choices=("fluent","onix","eclipse","nacar"),default="fluent")
    args=ap.parse_args()
    if os.name!="posix":ap.error("Linux lab only")
    out=args.output.resolve();source=args.source.resolve()
    if out.exists() or out.is_relative_to(source):ap.error("use a new output directory outside source")
    out.mkdir(parents=True)
    tree=out/"source"
    shutil.copytree(source,tree,ignore=shutil.ignore_patterns("target",".git","__pycache__"))
    patch_native(tree/"wayland-lab/src/native.rs",(ROOT/"scripts/grafito_gallery_native_056.rs").read_text(encoding="utf8"))
    env=dict(os.environ)
    env.setdefault("CARGO_TARGET_DIR",str(out/"target"))
    result=subprocess.run(["cargo","test","--manifest-path",str(tree/"wayland-lab/Cargo.toml"),"--locked","--no-default-features","--no-run","--message-format=json"],env=env,capture_output=True,text=True,check=True)
    (out/"build.log").write_text(result.stderr,encoding="utf8")
    binary=None
    for line in result.stdout.splitlines():
        try:item=json.loads(line)
        except json.JSONDecodeError:continue
        if item.get("reason")=="compiler-artifact" and item.get("profile",{}).get("test") and item["target"]["kind"]==["lib"] and item.get("executable"):
            binary=item["executable"]
    if not binary:raise RuntimeError("no gallery test executable")
    env.update(GRAFITO_GALLERY_EDITOR=str(tree/"wayland-lab/native-editor.py"),GRAFITO_GALLERY_STYLE=args.style)
    results=[]
    specs=[(f"settings-{p}","settings",p,"","") for p in ("home","display","graphics","look","audio","sounds","notifications","pointer","help")]
    specs.extend((m,m,"display","","") for m in ("monitor","launcher","overview","games","emoji","editor","control"))
    if args.style=="fluent":
        specs.extend([("graphics-click","settings","graphics","960,590","grafito-xwayland-mode=software"),
         ("sounds-open","settings","sounds","950,340",""),
         ("sounds-choice","settings","sounds","950,340;950,429","grafito-sonidos-estilo=clasico"),
         ("pointer-click","settings","pointer","1035,550","grafito-pointer-sensitivity=200")])
    if args.style=="nacar":
        specs.extend([("home-graphics-readback","settings","home","700,490;960,582","grafito-xwayland-mode=software"),
                      ("search-filter","settings","home","1035,95",""),
                      ("search-enter","settings","home","1035,95",""),
                      ("launcher-search","launcher","home","815,92",""),
                      ("present-event","settings","graphics","960,717","grafito-present-mode=event")])
    for name,mode,page,clicks,expect in specs:
        case=dict(env,GRAFITO_GALLERY_DIR=str(out/name),GRAFITO_GALLERY_MODE=mode,GRAFITO_GALLERY_PAGE=page)
        if clicks:case["GRAFITO_GALLERY_CLICKS"]=clicks
        if expect:case["GRAFITO_GALLERY_EXPECT"]=expect
        if name in ("search-filter","search-enter"):
            case["GRAFITO_GALLERY_KEYS"]="47,22,38,37,30,49"+(",28" if name=="search-enter" else "")
        if name=="launcher-search":case["GRAFITO_GALLERY_KEYS"]="31,20,18,30,50"
        if name=="present-event":case["GRAFITO_GALLERY_SCROLL"]="25"
        r=subprocess.run([binary,"--ignored","--exact","native::gallery_private::gallery_real_native_gtk","--nocapture"],env=case,capture_output=True,text=True,timeout=25)
        results.append(r.stdout+r.stderr)
        if r.returncode:raise RuntimeError(r.stdout+r.stderr)
        print(name, "PASS",flush=True)
    (out/"report.log").write_text("\n".join(results),encoding="utf8")
    print("GRAFITO_GALLERY_PASS",len(specs),"client atlas views")
if __name__=="__main__":main()
