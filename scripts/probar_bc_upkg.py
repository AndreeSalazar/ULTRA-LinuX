#!/usr/bin/env python3
"""Test staged GNU bc and dc with fixed mathematical oracles."""
import pathlib,subprocess
root=pathlib.Path("/tmp/ultra-daily-stage/usr/bin")
def exercise(name,expr,expected,args=()):
 r=subprocess.run([str(root/name),*args],input=expr.encode(),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=5)
 assert r.returncode==0 and not r.stderr,(expr,r.stderr)
 assert r.stdout.decode().replace("\\\n","").strip()==expected,(expr,r.stdout)
 print("CALC_PASS",name,expr.strip(),flush=True)
exercise("bc","0.1+0.2\n",".3")
exercise("bc","scale=30;1/7\n",".142857142857142857142857142857")
exercise("bc","2^128\n",str(2**128))
exercise("bc","scale=20;sqrt(2)\n","1.41421356237309504880")
exercise("bc","obase=16;255\n","FF")
exercise("bc","scale=50;1/3\n","."+"3"*50)
exercise("dc","2 128 ^ p\n",str(2**128))
print("ULTRA_BC_DC_STAGE_PASS")
