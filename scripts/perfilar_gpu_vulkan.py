#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Read-only Vulkan inventory; never selects a runtime rendering policy."""
import argparse, hashlib, json, platform, re, subprocess, sys
from pathlib import Path

IDENTITY=("deviceName","vendorID","deviceID","driverVersion","apiVersion","driverName","driverInfo","driverID")
LIMITS=("timestampPeriod","timestampComputeAndGraphics","maxComputeSharedMemorySize","maxComputeWorkGroupInvocations","maxImageDimension2D","nonCoherentAtomSize","bufferImageGranularity","minUniformBufferOffsetAlignment","subgroupSize")
FEATURES=("timelineSemaphore","synchronization2","dynamicRendering","bufferDeviceAddress","descriptorIndexing","shaderFloat16")
EXTENSIONS=("VK_EXT_memory_budget","VK_EXT_descriptor_buffer","VK_EXT_image_drm_format_modifier","VK_EXT_external_memory_dma_buf","VK_KHR_external_memory_fd","VK_KHR_external_semaphore_fd","VK_KHR_external_fence_fd","VK_KHR_external_memory_win32","VK_KHR_external_semaphore_win32","VK_KHR_external_fence_win32","VK_KHR_timeline_semaphore","VK_KHR_synchronization2","VK_KHR_dynamic_rendering")

def run(args):
    result=subprocess.run(args,capture_output=True,text=True,encoding="utf-8",errors="replace",timeout=30,creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
    if result.returncode:raise RuntimeError(f"{args[0]} returned {result.returncode}")
    return result.stdout

def get(text,key):
    match=re.search(r"(?m)^\s*"+re.escape(key)+r"\s*=\s*([^\r\n]+)",text)
    return match.group(1).strip() if match else None

def parse(text):
    names=re.findall(r"(?m)^\s*deviceName\s*=\s*([^\r\n]+)",text)
    if len(names)!=1:raise ValueError("Expected one physical Vulkan device; multi-GPU selection not validated")
    identity={k:get(text,k) for k in IDENTITY}
    for k in ("vendorID","deviceID","driverVersion","apiVersion"):
        if not identity[k]:raise ValueError("Missing identity: "+k)
        identity[k]=identity[k].split()[0]
    limits={k:get(text,k) for k in LIMITS}
    features={k:get(text,k)=="true" for k in FEATURES}
    extensions={k:bool(re.search(r"(?m)^\s*"+re.escape(k)+r"\s*:\s*extension revision",text)) for k in EXTENSIONS}
    queues=[]
    for m in re.finditer(r"(?ms)^\s*queueProperties\[(\d+)\]:\s*\n(.*?)(?=^\s*queueProperties\[\d+\]:|^VkPhysicalDeviceMemoryProperties:|\Z)",text):
        body=m.group(2)
        queues.append({"family":int(m.group(1)),"count":int(get(body,"queueCount")),"flags":get(body,"queueFlags").split(" | "),"timestamp_valid_bits":int(get(body,"timestampValidBits")),"platform_present":get(body,"present support")})
    heaps=[]
    for m in re.finditer(r"(?ms)^\s*memoryHeaps\[(\d+)\]:\s*\n(.*?)(?=^\s*memoryHeaps\[\d+\]:|^\s*memoryTypes\[0\]:|\Z)",text):
        body=m.group(2)
        size=re.match(r"\d+",get(body,"size") or "")
        if not size:raise ValueError("Missing heap size")
        heaps.append({"index":int(m.group(1)),"size_bytes":int(size.group()),"device_local":"MEMORY_HEAP_DEVICE_LOCAL_BIT" in body})
    if not queues or not heaps:raise ValueError("No queues or memory heaps")
    return {"identity":identity,"limits":limits,"features":features,"extensions":extensions,"queue_families":queues,"memory_heaps":heaps}

def linux_evidence(path):
    raw=path.read_bytes()
    s=raw.decode("utf-8",errors="replace")
    output={}
    for name in ("GRAFITO_FRAME_TIMING","GRAFITO_RENDER_STATS","GRAFITO_CLIENT_DMA_STATS","GRAFITO_MESH_STATS","GRAFITO_DIRECT_RESTORE_PASS","GRAFITO_SEAT_SUPERVISOR_RELEASE_PASS"):
        matches=re.findall(r"(?m)^"+name+r"[^\r\n]*",s)
        if matches:output[name]=matches[-1]
    output["exit_status"]=get(s,"salida")
    if not output.get("GRAFITO_FRAME_TIMING"):raise ValueError("No physical frame timing in supplied report")
    return {"report_sha256":hashlib.sha256(raw).hexdigest(),"metrics":output,"scope":"Linux physical host presentation, not game FPS; last session only"}

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--output",type=Path,required=True)
    ap.add_argument("--linux-report",type=Path)
    ap.add_argument("--stdin",action="store_true",help="Parse vulkaninfo piped from the current shell")
    ns=ap.parse_args()
    profile=parse(sys.stdin.read() if ns.stdin else run(["vulkaninfo"]))
    profile["schema"]=1
    profile["platform"]=platform.system()
    profile["scope"]="Vulkan advertised capabilities; no stress test, no policy activation"
    if ns.linux_report:profile["linux_evidence"]=linux_evidence(ns.linux_report)
    key={k:profile["identity"][k] for k in ("vendorID","deviceID","driverVersion","apiVersion")}
    key["platform"]=profile["platform"]
    profile["capability_key_sha256"]=hashlib.sha256(json.dumps(key,sort_keys=True).encode()).hexdigest()
    profile["linux_runtime_policy"]="unvalidated; Linux driver/DRM/KMS capabilities and regression tests required"
    ns.output.parent.mkdir(parents=True,exist_ok=True)
    with ns.output.open("x",encoding="utf-8",newline="\n") as f:json.dump(profile,f,indent=2,ensure_ascii=False);f.write("\n")
    print("GRAFITO_GPU_PROFILE_PASS",profile["identity"]["deviceName"],profile["identity"]["apiVersion"],len(profile["queue_families"]),profile["scope"])
if __name__=="__main__":main()
