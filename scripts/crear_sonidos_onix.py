#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Ónix: subtler remaster of ULTRA's own existing event sounds, no external samples.

Deterministic offline PCM; original files are never changed. This is not music.
"""
import argparse
import math
import struct
import wave
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
DESKTOP=ROOT/"src/rootfs/desktop"
EVENTS=("inicio","captura","critico","juego","juego-salir","ventana-abrir",
        "ventana-cerrar","escritorio","aviso","menu","volumen","portapapeles","proceso","error")
def read_pcm(path):
    with wave.open(str(path),"rb") as f:
        if (f.getnchannels(),f.getsampwidth(),f.getframerate(),f.getcomptype())!=(1,2,22050,"NONE"):
            raise ValueError(f"unexpected PCM: {path.name}")
        n=f.getnframes()
        if not 1<=n<=22050:raise ValueError("event must be under one second")
        return struct.unpack(f"<{n}h",f.readframes(n))
def soften(samples,event):
    """A soft low-pass, rounded transients and bounded peak; no new melody."""
    # Keep critical and error distinct, but remove square-wave harshness.
    cutoff={"critico":1750,"error":1250,"captura":2300,"inicio":1700}.get(event,1550)
    a=1-math.exp(-2*math.pi*cutoff/22050)
    attack=min(120,max(8,len(samples)//10))
    release=min(330,max(8,len(samples)//4))
    prev=0.;output=[]
    for i,val in enumerate(samples):
        prev+=a*(val-prev)
        edge=min(1.,i/attack,(len(samples)-1-i)/release)
        output.append(prev*(0.5-0.5*math.cos(math.pi*edge))*.72)
    # Preserve relative levels, do not amplify quiet events.
    peak=max(abs(x) for x in output)
    gain=min(1.,8200/max(1.,peak))
    return tuple(round(v*gain) for v in output)
def store(path,values):
    with wave.open(str(path),"wb") as f:
        f.setnchannels(1);f.setsampwidth(2);f.setframerate(22050)
        f.writeframes(struct.pack(f"<{len(values)}h",*values))
def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--preview",type=Path,help="writes an A/B sequence of six original and remastered effects")
    args=parser.parse_args()
    assets={}
    for event in EVENTS:
        original=read_pcm(DESKTOP/f"sonido-{event}.wav")
        new=soften(original,event);assets[event]=(original,new)
        store(DESKTOP/f"sonido-onix-{event}.wav",new)
        print(f"{event}: {len(new)/22050:.3f}s peak={max(map(abs,new))}")
    if args.preview:
        args.preview.parent.mkdir(parents=True,exist_ok=True)
        # Six pairs: classic, silence, Ónix. Reduce both for comfortable listening.
        out=[]
        for event in ("inicio","menu","ventana-abrir","aviso","captura","critico"):
            for values in assets[event]:
                out.extend(round(v*.65) for v in values);out.extend([0]*int(22050*.5))
            out.extend([0]*int(22050*.55))
        store(args.preview,out)
if __name__=="__main__":main()
