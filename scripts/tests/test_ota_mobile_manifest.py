#!/usr/bin/env python3
"""ota-mobile-manifest.py 单测（离线；minisign 测试钥 + 本地 HTTP 服务器，不碰生产钥/线上）。

运行（Jmail 目录下）：
    python -m unittest discover -s scripts/tests -p "test_ota_mobile_manifest.py" -v
"""
from __future__ import annotations

import copy
import hashlib
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPT = HERE.parent / "ota-mobile-manifest.py"
REPO = HERE.parent.parent
MINISIGN = REPO / "core" / ".tools" / "minisign" / "minisign-win64" / "minisign.exe"

_spec = importlib.util.spec_from_file_location("ota_mobile_manifest", SCRIPT)
mod = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(mod)


class _Server:
    """本地静态服务器：/downloads/* 与 /ota/mobile/*；manifest/.sig 默认带 Cache-Control: no-cache。"""

    def __init__(self, root: Path, no_cache: bool = True):
        self.root = root
        self.no_cache = no_cache
        self.requests: list[tuple[str, str]] = []

        class Handler(BaseHTTPRequestHandler):
            server_version = "OtaTest/1"

            def log_message(self, *a):  # 静音
                pass

            def _serve(self, head: bool):
                self.server.srv.requests.append((self.command, self.path))
                rel = self.path.split("?", 1)[0].lstrip("/")
                target = (self.server.srv.root / rel).resolve()
                if self.server.srv.root.resolve() not in target.parents and target != self.server.srv.root.resolve():
                    self.send_error(403)
                    return
                if not target.is_file():
                    self.send_error(404)
                    return
                data = target.read_bytes()
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(len(data)))
                if self.server.srv.no_cache and self.path.startswith("/ota/mobile/"):
                    self.send_header("Cache-Control", "no-cache, must-revalidate")
                self.end_headers()
                if not head:
                    self.wfile.write(data)

            def do_GET(self):
                self._serve(False)

            def do_HEAD(self):
                self._serve(True)

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.httpd.srv = self
        self.port = self.httpd.server_address[1]
        self.base = f"http://127.0.0.1:{self.port}"
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.httpd.shutdown()
        self.httpd.server_close()
        self.thread.join(timeout=5)


class OtaManifestTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = Path(tempfile.mkdtemp(prefix="jmail-ota-test-"))
        cls.keys = cls.tmp / "keys"
        cls.keys.mkdir()
        cls.pub = cls.keys / "test.pub"
        cls.sec = cls.keys / "test.key"
        cls.pw = cls.keys / "empty.pw"
        cls.pw.write_bytes(b"")
        r = subprocess.run(
            [str(MINISIGN), "-G", "-W", "-p", str(cls.pub), "-s", str(cls.sec)],
            capture_output=True,
        )
        if r.returncode != 0:
            raise RuntimeError(f"minisign keygen failed: {r.stderr!r}")
        cls.key_id, cls.pub_raw = mod.load_minisign_pubkey(cls.pub)
        cls.pub_hex = cls.pub_raw.hex()

        cls.rel = cls.tmp / "releases" / "v0.9.0"
        cls.rel.mkdir(parents=True)
        cls.artifacts = {
            "Jmail-0.9.0-cn-arm64.apk": bytes(range(256)) * 16,
            "Jmail-0.9.0-cn-armv7.apk": bytes(range(128)) * 13,
            "Jmail-0.9.0-harmony-signed.hap": b"HAP!" * 700,
        }
        for name, data in cls.artifacts.items():
            (cls.rel / name).write_bytes(data)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp, ignore_errors=True)

    # ---- helpers ----

    def _build(self, out: Path, *extra: str):
        cmd = [
            sys.executable, str(SCRIPT), "build",
            "--version", "0.9.0",
            "--android-version-code", "9000",
            "--harmony-version-code", "40",
            "--releases", str(self.rel),
            "--out-dir", str(out),
            "--minisign", str(MINISIGN),
            "--secret-key", str(self.sec),
            "--pubkey-file", str(self.pub),
            "--password-file", str(self.pw),
            "--notes", "测试更新说明：中文/emoji 🚀 与引号 \"q\" 原样转义",
            "--generated-at", "2026-12-20T08:00:00+08:00",
            "--allow-non-production-key",
        ] + list(extra)
        return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")

    def _run(self, *args: str):
        return subprocess.run(
            [sys.executable, str(SCRIPT), *args],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )

    def _new_out(self, name: str) -> Path:
        out = self.tmp / f"out-{name}"
        if out.exists():
            shutil.rmtree(out)
        return out

    def _serve_tree(self, out: Path, channel: str = "stable") -> Path:
        root = self.tmp / f"www-{out.name}"
        if root.exists():
            shutil.rmtree(root)
        (root / "downloads").mkdir(parents=True)
        for name in self.artifacts:
            shutil.copyfile(self.rel / name, root / "downloads" / name)
        target = root / ("ota/mobile/beta" if channel == "beta" else "ota/mobile")
        target.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(out / "manifest.json", target / "manifest.json")
        shutil.copyfile(out / "manifest.json.sig", target / "manifest.json.sig")
        return root

    # ---- build ----

    def test_build_creates_valid_signed_manifest(self):
        out = self._new_out("basic")
        r = self._build(out)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("OTA-MANIFEST-BUILD-RESULT=PASS", r.stdout)
        mb = (out / "manifest.json").read_bytes()
        sb = (out / "manifest.json.sig").read_bytes()
        self.assertEqual(len(sb), 64)
        self.assertNotIn(b"\r", mb)
        self.assertTrue(mb.endswith(b"\n"))
        obj = json.loads(mb.decode("utf-8"))
        self.assertEqual(
            obj["platforms"]["android"]["variants"][0]["notes"],
            "测试更新说明：中文/emoji 🚀 与引号 \"q\" 原样转义",
        )
        self.assertEqual(list(obj.keys()), ["schema", "mobile", "purpose", "channel", "generatedAt", "platforms"])
        self.assertEqual(obj["schema"], "jmail.ota.mobile/1")
        self.assertEqual(obj["purpose"], "ota-mobile-manifest")
        self.assertEqual(obj["mobile"], {"schema": "jmail.ota.mobile/1", "channel": "stable"})
        self.assertEqual(obj["channel"], "stable")
        self.assertEqual(obj["platforms"]["android"]["appId"], "cn.jmail.app")
        self.assertEqual(obj["platforms"]["harmony"]["appId"], "com.jmail.app")
        av = obj["platforms"]["android"]["variants"]
        self.assertEqual([v["abi"] for v in av], ["arm64-v8a", "armeabi-v7a"])
        for v in av:
            name = Path(v["url"]).name
            data = self.artifacts[name]
            self.assertEqual(v["size"], len(data))
            self.assertEqual(v["sha256"], hashlib.sha256(data).hexdigest())
            self.assertTrue(v["url"].startswith("https://jmail.cn/downloads/"))
            self.assertEqual(v["versionCode"], 9000)
            self.assertEqual(v["minSdk"], 29)
            self.assertEqual(v["minVersion"], "0.9.0")
            self.assertEqual(v["rolloutPercent"], 100)
            self.assertEqual(v["publishedAt"], "2026-12-20T08:00:00+08:00")
        hv = obj["platforms"]["harmony"]["variants"][0]
        self.assertEqual((hv["versionCode"], hv["api"], hv["channel"]), (40, 12, "stable"))
        self.assertTrue(hv["url"].endswith("Jmail-0.9.0-harmony-signed.hap"))
        # 独立验签（不经脚本）：同口径 raw Ed25519
        self.assertTrue(mod.verify_raw_signature(self.pub_raw, mb, sb))
        # 脚本自验
        v = self._run("verify-local", "--manifest", str(out / "manifest.json"), "--pubkey-file", str(self.pub))
        self.assertEqual(v.returncode, 0, v.stdout + v.stderr)
        self.assertIn("OTA-MANIFEST-VERIFY-LOCAL-RESULT=PASS", v.stdout)

    def test_build_requires_explicit_allow_for_nonproduction_key(self):
        out = self._new_out("noprod")
        cmd = [
            sys.executable, str(SCRIPT), "build", "--version", "0.9.0",
            "--android-version-code", "9000", "--apk64", str(self.rel / "Jmail-0.9.0-cn-arm64.apk"),
            "--out-dir", str(out), "--minisign", str(MINISIGN), "--secret-key", str(self.sec),
            "--pubkey-file", str(self.pub), "--password-file", str(self.pw),
        ]
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("公钥不是生产移动清单公钥", r.stderr)
        self.assertFalse((out / "manifest.json").exists())

    def test_build_explicit_artifacts_and_single_platform(self):
        out = self._new_out("oneplat")
        r = self._build(out, "--no-such-flag")  # 先确认参数解析 fail-closed
        self.assertNotEqual(r.returncode, 0)
        cmd = [
            sys.executable, str(SCRIPT), "build", "--version", "0.9.0",
            "--android-version-code", "9000",
            "--apk64", str(self.rel / "Jmail-0.9.0-cn-arm64.apk"),
            "--channel", "beta", "--out-dir", str(out),
            "--minisign", str(MINISIGN), "--secret-key", str(self.sec),
            "--pubkey-file", str(self.pub), "--password-file", str(self.pw),
            "--allow-non-production-key",
        ]
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        obj = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(obj["channel"], "beta")
        self.assertEqual(set(obj["platforms"].keys()), {"android"})
        self.assertEqual(obj["platforms"]["android"]["variants"][0]["channel"], "beta")

    def test_build_missing_version_code_fails(self):
        out = self._new_out("novc")
        r = self._run(
            "build", "--version", "0.9.0", "--releases", str(self.rel), "--out-dir", str(out),
            "--minisign", str(MINISIGN), "--secret-key", str(self.sec),
            "--pubkey-file", str(self.pub), "--password-file", str(self.pw), "--allow-non-production-key",
        )
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("--android-version-code", r.stderr)

    # ---- verify-local / schema ----

    def test_verify_local_rejects_tampering_and_bad_sig_length(self):
        out = self._new_out("tamper")
        self.assertEqual(self._build(out).returncode, 0)
        m = bytearray((out / "manifest.json").read_bytes())
        s = (out / "manifest.json.sig").read_bytes()
        # 篡改 manifest 1 字节（即使仍是合法 JSON 空白）
        m2 = bytearray(m)
        idx = m2.index(b"\n")
        m2[idx] = ord(" ")
        bad_manifest = self.tmp / "bad-manifest.json"
        bad_manifest.write_bytes(bytes(m2))
        (self.tmp / "bad-manifest.json.sig").write_bytes(s)
        r = self._run("verify-local", "--manifest", str(bad_manifest), "--pubkey-file", str(self.pub))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("验签失败", r.stderr)
        # 篡改 sig 1 字节
        s2 = bytearray(s)
        s2[0] ^= 0x01
        (self.tmp / "bad.sig").write_bytes(bytes(s2))
        r = self._run("verify-local", "--manifest", str(out / "manifest.json"), "--sig", str(self.tmp / "bad.sig"),
                      "--pubkey-file", str(self.pub))
        self.assertNotEqual(r.returncode, 0)
        # sig 长度 63
        (self.tmp / "short.sig").write_bytes(s[:63])
        r = self._run("verify-local", "--manifest", str(out / "manifest.json"), "--sig", str(self.tmp / "short.sig"),
                      "--pubkey-file", str(self.pub))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("64", r.stderr)
        # 错公钥
        r = self._run("verify-local", "--manifest", str(out / "manifest.json"), "--pubkey-hex",
                      "00" * 32)
        self.assertNotEqual(r.returncode, 0)

    def test_validate_manifest_rejects_schema_confusions(self):
        out = self._new_out("schema")
        self.assertEqual(self._build(out).returncode, 0)
        good = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        mod.validate_manifest(good, expected_channel="stable")

        def bad(mut, needle):
            o = copy.deepcopy(good)
            mut(o)
            with self.assertRaises(mod.OtaError) as cm:
                mod.validate_manifest(o)
            self.assertIn(needle, str(cm.exception))

        # Windows latest.json 形状
        bad(lambda o: o.update({"signature": "", "pub_date": "2026-12-20"}), "Windows latest.json")
        bad(lambda o: o.update({"purpose": "windows-update"}), "purpose")
        bad(lambda o: o.update({"schema": "jmail.ota.mobile/2"}), "schema")
        bad(lambda o: o["mobile"].update({"channel": "beta"}), "channel")
        bad(lambda o: o["platforms"]["android"].update({"appId": "com.jmail.app"}), "appId")
        bad(lambda o: o["platforms"]["harmony"].update({"appId": "cn.jmail.app"}), "appId")
        bad(lambda o: o["platforms"]["android"]["variants"][0].update({"url": "http://jmail.cn/downloads/x.apk"}), "https")
        bad(lambda o: o["platforms"]["android"]["variants"][0].update({"url": "https://evil.example/x.apk"}), "白名单")
        bad(lambda o: o["platforms"]["android"]["variants"][0].update({"url": "https://jmail.cn/downloads/x.exe"}), ".apk")
        bad(lambda o: o["platforms"]["harmony"]["variants"][0].update({"url": "https://jmail.cn/downloads/x.apk"}), ".hap")
        bad(lambda o: o["platforms"]["android"]["variants"][0].update({"sha256": "A" * 64}), "sha256")
        bad(lambda o: o["platforms"]["android"]["variants"][0].update({"size": 0}), "size")
        bad(lambda o: o["platforms"]["android"]["variants"][0].update({"rolloutPercent": 101}), "rolloutPercent")
        bad(lambda o: o["platforms"]["android"]["variants"][0].pop("minSdk"), "字段集")
        bad(lambda o: o["platforms"]["android"]["variants"][0].update({"extra": 1}), "字段集")
        bad(lambda o: o["platforms"]["android"]["variants"][1].update({"abi": "arm64-v8a"}), "abi 重复")
        bad(lambda o: o["platforms"]["harmony"]["variants"][0].update({"version": "0.9.1"}), "version 必须一致")
        bad(lambda o: o.update({"generatedAt": "2026-12-20T08:00:00"}), "时区")
        bad(lambda o: o["platforms"].update({"ios": {"appId": "x", "variants": []}}), "未知平台")
        # 期望渠道不符
        with self.assertRaises(mod.OtaError) as cm:
            mod.validate_manifest(good, expected_channel="beta")
        self.assertIn("期望", str(cm.exception))

    def test_parse_minisig_rejects_prehashed_algorithm(self):
        raw74 = b"ED" + b"\x00" * 8 + b"\x11" * 64
        text = "untrusted comment: x\n" + mod.base64.b64encode(raw74).decode() + "\ntrusted comment: x\nAAAA\n"
        with self.assertRaises(mod.OtaError) as cm:
            mod.parse_minisig_legacy(text, b"\x00" * 8)
        self.assertIn("legacy 'Ed'", str(cm.exception))

    # ---- verify-artifacts / verify-online ----

    def test_verify_online_and_artifacts_pass(self):
        out = self._new_out("online-ok")
        self.assertEqual(self._build(out).returncode, 0)
        root = self._serve_tree(out)
        with _Server(root) as srv:
            r = self._run("verify-online", "--channel", "stable", "--base-url", srv.base,
                          "--fetch-base", srv.base, "--pubkey-file", str(self.pub),
                          "--local-dir", str(out))
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertIn("OTA-MANIFEST-ONLINE-RESULT=PASS", r.stdout)
            self.assertEqual(r.stdout.count("ARTIFACT "), 3)
            self.assertTrue(all("RESULT=PASS" in line for line in r.stdout.splitlines() if line.startswith("ARTIFACT ")))
            # 顺序：先取 manifest，再取 .sig，再取产物（HEAD 后 GET）
            reqs = srv.requests
            self.assertEqual(reqs[0][0], "GET")
            self.assertTrue(reqs[0][1].endswith("/ota/mobile/manifest.json"))
            self.assertTrue(reqs[1][1].endswith("/ota/mobile/manifest.json.sig"))
            self.assertEqual(reqs[2][0], "HEAD")

            r = self._run("verify-artifacts", "--manifest", str(out / "manifest.json"),
                          "--fetch-base", srv.base, "--pubkey-file", str(self.pub))
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertIn("OTA-MANIFEST-ARTIFACTS-RESULT=PASS", r.stdout)

    def test_verify_online_rejects_tampered_manifest_sig_and_artifacts(self):
        out = self._new_out("online-bad")
        self.assertEqual(self._build(out).returncode, 0)
        root = self._serve_tree(out)
        mp = root / "ota/mobile/manifest.json"
        orig_m = mp.read_bytes()
        orig_s = (root / "ota/mobile/manifest.json.sig").read_bytes()
        with _Server(root) as srv:
            # 1) 篡改线上 manifest 1 字节（同长度）
            mp.write_bytes(orig_m.replace(b'"stable"', b'"stablf"', 1))
            r = self._run("verify-online", "--base-url", srv.base, "--fetch-base", srv.base,
                          "--pubkey-file", str(self.pub))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("验签失败", r.stderr)
            # 2) manifest 恢复，篡改 sig
            mp.write_bytes(orig_m)
            bad_s = bytearray(orig_s)
            bad_s[5] ^= 0x40
            (root / "ota/mobile/manifest.json.sig").write_bytes(bytes(bad_s))
            r = self._run("verify-online", "--base-url", srv.base, "--fetch-base", srv.base,
                          "--pubkey-file", str(self.pub))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("验签失败", r.stderr)
            # 3) manifest+sig 恢复，篡改产物同长度 1 字节 → sha 不符
            (root / "ota/mobile/manifest.json.sig").write_bytes(orig_s)
            ap = root / "downloads/Jmail-0.9.0-cn-arm64.apk"
            orig_a = ap.read_bytes()
            ap.write_bytes(bytes([orig_a[0] ^ 0xFF]) + orig_a[1:])
            r = self._run("verify-online", "--base-url", srv.base, "--fetch-base", srv.base,
                          "--pubkey-file", str(self.pub))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("sha256", r.stdout + r.stderr)
            # 4) 产物 404
            ap.unlink()
            r = self._run("verify-online", "--base-url", srv.base, "--fetch-base", srv.base,
                          "--pubkey-file", str(self.pub))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("404", r.stdout + r.stderr)

    def test_verify_online_requires_no_cache(self):
        out = self._new_out("nocache")
        self.assertEqual(self._build(out).returncode, 0)
        root = self._serve_tree(out)
        with _Server(root, no_cache=False) as srv:
            r = self._run("verify-online", "--base-url", srv.base, "--fetch-base", srv.base,
                          "--pubkey-file", str(self.pub))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("Cache-Control", r.stderr)
            r = self._run("verify-online", "--base-url", srv.base, "--fetch-base", srv.base,
                          "--pubkey-file", str(self.pub), "--allow-missing-no-cache")
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_verify_online_beta_path_and_channel_mismatch(self):
        out = self._new_out("beta")
        r = self._build(out, "--channel", "beta")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        root = self._serve_tree(out, channel="beta")
        with _Server(root) as srv:
            r = self._run("verify-online", "--channel", "beta", "--base-url", srv.base,
                          "--fetch-base", srv.base, "--pubkey-file", str(self.pub))
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertIn("channel=beta", r.stdout)
            # 把 beta 清单放到 stable 路径 → 验签通过但 channel 不符，必须拒绝
            sp = root / "ota/mobile/manifest.json"
            shutil.copyfile(root / "ota/mobile/beta/manifest.json", sp)
            shutil.copyfile(root / "ota/mobile/beta/manifest.json.sig", str(sp) + ".sig")
            r = self._run("verify-online", "--channel", "stable", "--base-url", srv.base,
                          "--fetch-base", srv.base, "--pubkey-file", str(self.pub))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("channel", r.stderr)
            # beta 路径不存在时直接失败
            r = self._run("verify-online", "--channel", "beta", "--base-url", srv.base,
                          "--pubkey-file", str(self.pub))
            (root / "ota/mobile/beta/manifest.json").unlink()
            r = self._run("verify-online", "--channel", "beta", "--base-url", srv.base,
                          "--fetch-base", srv.base, "--pubkey-file", str(self.pub))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("404", r.stderr)

    def test_verify_online_local_mismatch_fails(self):
        out1 = self._new_out("local1")
        out2 = self._new_out("local2")
        self.assertEqual(self._build(out1, "--rollout-percent", "100").returncode, 0)
        self.assertEqual(self._build(out2, "--rollout-percent", "50").returncode, 0)
        root = self._serve_tree(out1)  # 线上是 out1
        with _Server(root) as srv:
            r = self._run("verify-online", "--base-url", srv.base, "--fetch-base", srv.base,
                          "--pubkey-file", str(self.pub), "--local-dir", str(out2))
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("不一致", r.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
