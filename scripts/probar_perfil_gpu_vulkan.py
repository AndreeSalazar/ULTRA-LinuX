#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Synthetic parser checks; never invokes Vulkan or accesses hardware."""
import importlib.util, json, tempfile, unittest
from pathlib import Path
P=Path(__file__).with_name("perfilar_gpu_vulkan.py")
spec=importlib.util.spec_from_file_location("gpu_profile",P)
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
SYNTHETIC="""deviceName = Fixture GPU
vendorID = 0x10de
deviceID = 0x2504
driverVersion = 610.88.0.0 (123)
apiVersion = 1.4.341 (456)
deviceUUID = SECRET-MUST-NOT-SAVE
timelineSemaphore = true
VK_KHR_external_memory_win32 : extension revision 1
VkQueueFamilyProperties:
    queueProperties[0]:
        queueCount = 16
        queueFlags = QUEUE_GRAPHICS_BIT | QUEUE_COMPUTE_BIT
        timestampValidBits = 64
        present support = true
VkPhysicalDeviceMemoryProperties:
    memoryHeaps[0]:
        size = 1000 (0x3e8)
        flags: count = 1
            MEMORY_HEAP_DEVICE_LOCAL_BIT
    memoryTypes[0]:
        heapIndex = 0
"""
class ProfileTests(unittest.TestCase):
    def test_capabilities(self):
        p=m.parse(SYNTHETIC);self.assertEqual(p["queue_families"][0]["count"],16)
        self.assertEqual(p["memory_heaps"],[{"index":0,"size_bytes":1000,"device_local":True}])
        self.assertTrue(p["features"]["timelineSemaphore"])
        self.assertFalse(p["extensions"]["VK_EXT_external_memory_dma_buf"])
        self.assertNotIn("SECRET",json.dumps(p))
    def test_multi_gpu_rejected(self):
        with self.assertRaises(ValueError):m.parse(SYNTHETIC+"\ndeviceName = Other")
    def test_missing_identity_rejected(self):
        with self.assertRaises(ValueError):m.parse(SYNTHETIC.replace("vendorID","vendorMissing"))
    def test_report_scope(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"report";p.write_text("salida=0\nGRAFITO_FRAME_TIMING active_fps=74 scope=host_completed_flips\n",encoding="utf-8")
            evidence=m.linux_evidence(p)
            self.assertEqual(evidence["metrics"]["exit_status"],"0")
            self.assertIn("not game FPS",evidence["scope"])
if __name__=="__main__":unittest.main(verbosity=2)
