#!/usr/bin/env python3
"""Jmail 移动端 OTA 清单（/ota/mobile/manifest.json + manifest.json.sig）生成/签名/回读脚本。

规格：Jmail/docs/ota-mobile-manifest.md
- 清单：python json.dumps(ensure_ascii=False) 稳定字节（UTF-8，indent=2，末尾 LF，禁止 CR）。
- 签名：沿用现有 minisign legacy `-S -l`（raw Ed25519 over manifest 原始字节，不做 canonical JSON）；
  `.sig` = 从 .minisig 第 2 行 base64（74B = "Ed" + keyid8 + sig64）解出的 **64 字节 raw 签名**。
  prehashed "ED"（算法字节非 "Ed"）一律 fail-closed。
- 公钥：沿用生产 minisign.pub 的 raw 32B；
  hex = dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87。
- 发布硬序（docs/08-engineering-release.md §7.3.2）：
    1) build 生成（本地）
    2) 上传产物到 /downloads/
    3) verify-artifacts（线上产物 HEAD 200 + GET 200 + size/sha256 对齐）→ PASS
    4) 上传 manifest.json.sig，再上传 manifest.json（切换点）
    5) verify-online（线上 manifest+sig 原字节 raw 验签 + schema + 所有产物回读）→ PASS

子命令：
  build             从发布产物生成 manifest.json + manifest.json.sig（并自验）
  verify-local      校验本地 manifest+sig（raw 验签先于解析，再校 schema）
  verify-artifacts  校验清单里所有 variant URL：HEAD 200 + GET 200 + size + sha256
  verify-online     拉线上 manifest+sig（no-cache）→ raw 验签 → schema → 产物回读

本脚本不执行上传；上传由发布脚本/发布会话按硬序完成。口令只从文件读入并只经 stdin 传给 minisign，
不打印、不落盘。
"""
from __future__ import annotations

import argparse
import base64
import datetime
import hashlib
import json
import re
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit

try:  # 控制台/重定向统一 UTF-8，避免中文报错信息在 cp936 下抛 UnicodeEncodeError
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
except Exception:  # pragma: no cover
    pass

REPO_ROOT = Path(__file__).resolve().parent.parent
WORKSPACE_ROOT = REPO_ROOT.parent

SCHEMA = "jmail.ota.mobile/1"
PURPOSE = "ota-mobile-manifest"
PROD_PUBKEY_HEX = "dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87"
ANDROID_APP_ID = "cn.jmail.app"
HARMONY_APP_ID = "com.jmail.app"
ALLOWED_ABIS = ("arm64-v8a", "armeabi-v7a")
CHANNELS = ("stable", "beta")
MANIFEST_PATHS = {
    "stable": "/ota/mobile/manifest.json",
    "beta": "/ota/mobile/beta/manifest.json",
}
ALLOWED_HOSTS = ("jmail.cn", "www.jmail.cn", "jmail.vip", "www.jmail.vip")
DEFAULT_BASE_URL = "https://jmail.cn"
DEFAULT_DOWNLOADS_BASE = "https://jmail.cn/downloads"

DEFAULT_MINISIGN = REPO_ROOT / "core" / ".tools" / "minisign" / "minisign-win64" / "minisign.exe"
DEFAULT_VAULT = WORKSPACE_ROOT / "secrets-vault" / "jmail" / "minisign"
DEFAULT_SECRET_KEY = DEFAULT_VAULT / "minisign.key"
DEFAULT_PUBKEY_FILE = DEFAULT_VAULT / "minisign.pub"
DEFAULT_PASSWORD_FILE = DEFAULT_VAULT / "MINISIGN_PASSWORD"

SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
VERSION_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?$")

ANDROID_VARIANT_KEYS = (
    "abi", "version", "versionCode", "url", "sha256", "size", "minSdk",
    "channel", "minVersion", "notes", "publishedAt", "rolloutPercent",
)
HARMONY_VARIANT_KEYS = (
    "version", "versionCode", "url", "sha256", "size", "api",
    "channel", "minVersion", "notes", "publishedAt", "rolloutPercent",
)
TOP_LEVEL_KEYS = ("schema", "mobile", "purpose", "channel", "generatedAt", "platforms")


class OtaError(Exception):
    """脚本内所有可预期失败（失败即非零退出，不吞错）。"""


# ---------------------------------------------------------------- 基础工具

def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def is_int(v) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def now_iso() -> str:
    tz = datetime.timezone(datetime.timedelta(hours=8))
    return datetime.datetime.now(tz).replace(microsecond=0).isoformat()


def parse_iso8601(value, field: str) -> None:
    if not isinstance(value, str) or not value:
        raise OtaError(f"{field} 必须是 ISO8601 字符串")
    try:
        dt = datetime.datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError as e:
        raise OtaError(f"{field} 不是合法 ISO8601: {value!r} ({e})")
    if dt.tzinfo is None:
        raise OtaError(f"{field} 必须带时区（如 +08:00）: {value!r}")


def validate_http_url(url, field: str, suffix: str) -> None:
    if not isinstance(url, str):
        raise OtaError(f"{field} 必须是字符串")
    parts = urlsplit(url)
    if parts.scheme != "https":
        raise OtaError(f"{field} 必须是 https URL: {url!r}")
    if parts.hostname not in ALLOWED_HOSTS:
        raise OtaError(f"{field} 主机不在白名单 {ALLOWED_HOSTS}: {url!r}")
    if not parts.path.endswith(suffix):
        raise OtaError(f"{field} 路径必须以 {suffix} 结尾: {url!r}")
    if parts.username or parts.password or parts.fragment:
        raise OtaError(f"{field} 不允许 userinfo/fragment: {url!r}")


def req(cond: bool, msg: str) -> None:
    if not cond:
        raise OtaError(msg)


# ---------------------------------------------------------------- 清单校验（客户端同口径）

def _check_variant_common(v: dict, keys: tuple, manifest_channel: str, label: str) -> None:
    req(isinstance(v, dict), f"{label} 必须是对象")
    req(len(v) == len(keys) and set(v.keys()) == set(keys),
        f"{label} 字段集不符: 期望 {list(keys)}，实际 {list(v.keys())}")
    for f in ("version", "minVersion"):
        req(isinstance(v[f], str) and bool(VERSION_RE.match(v[f])), f"{label}.{f} 版本格式非法: {v[f]!r}")
    req(is_int(v["versionCode"]) and v["versionCode"] > 0, f"{label}.versionCode 必须是正整数")
    req(isinstance(v["url"], str), f"{label}.url 必须是字符串")
    req(isinstance(v["sha256"], str) and bool(SHA256_RE.match(v["sha256"])), f"{label}.sha256 必须是 64 位小写 hex")
    req(is_int(v["size"]) and v["size"] > 0, f"{label}.size 必须是正整数")
    req(v["channel"] in CHANNELS, f"{label}.channel 非法: {v['channel']!r}")
    req(v["channel"] == manifest_channel, f"{label}.channel={v['channel']!r} 与清单 channel={manifest_channel!r} 不一致")
    req(isinstance(v["notes"], str), f"{label}.notes 必须是字符串")
    parse_iso8601(v["publishedAt"], f"{label}.publishedAt")
    req(is_int(v["rolloutPercent"]) and 0 <= v["rolloutPercent"] <= 100,
        f"{label}.rolloutPercent 必须是 0..100 整数")


def validate_manifest(obj, expected_channel: str | None = None) -> dict:
    """校验清单结构与安全不变量；失败抛 OtaError。必须在 raw 验签通过之后调用。

    防 Windows latest.json 混用：schema/purpose/mobile 域缺一不可，且显式拒绝 latest.json 特征字段。
    """
    req(isinstance(obj, dict), "清单顶层必须是 JSON object")
    for win_key in ("signature", "pub_date", "min_version", "$comment"):
        req(win_key not in obj, f"清单含 Windows latest.json 特征字段 {win_key!r}，拒绝混用")
    req(len(obj) == len(TOP_LEVEL_KEYS) and set(obj.keys()) == set(TOP_LEVEL_KEYS),
        f"顶层字段集不符: 期望 {list(TOP_LEVEL_KEYS)}，实际 {list(obj.keys())}")
    req(obj["schema"] == SCHEMA, f"schema 必须为 {SCHEMA!r}: {obj['schema']!r}")
    req(obj["purpose"] == PURPOSE, f"purpose 必须为 {PURPOSE!r}: {obj['purpose']!r}")
    mobile = obj["mobile"]
    req(isinstance(mobile, dict) and set(mobile.keys()) == {"schema", "channel"},
        "mobile 域必须是 {schema, channel} 对象")
    req(mobile["schema"] == SCHEMA, f"mobile.schema 必须为 {SCHEMA!r}")
    channel = obj["channel"]
    req(channel in CHANNELS, f"channel 非法: {channel!r}")
    req(mobile["channel"] == channel, f"mobile.channel={mobile['channel']!r} 与顶层 channel={channel!r} 不一致")
    if expected_channel is not None:
        req(channel == expected_channel, f"清单 channel={channel!r} 与期望 {expected_channel!r} 不一致")
    parse_iso8601(obj["generatedAt"], "generatedAt")

    platforms = obj["platforms"]
    req(isinstance(platforms, dict) and platforms, "platforms 必须是非空对象")
    req(set(platforms.keys()) <= {"android", "harmony"}, f"platforms 含未知平台: {list(platforms.keys())}")

    versions: set[str] = set()

    android = platforms.get("android")
    if android is not None:
        req(isinstance(android, dict) and set(android.keys()) == {"appId", "variants"},
            "platforms.android 必须是 {appId, variants} 对象")
        req(android["appId"] == ANDROID_APP_ID, f"platforms.android.appId 必须为 {ANDROID_APP_ID!r}")
        variants = android["variants"]
        req(isinstance(variants, list) and variants, "platforms.android.variants 必须是非空数组")
        seen: set[str] = set()
        for i, v in enumerate(variants):
            label = f"platforms.android.variants[{i}]"
            _check_variant_common(v, ANDROID_VARIANT_KEYS, channel, label)
            req(v["abi"] in ALLOWED_ABIS, f"{label}.abi 非法: {v['abi']!r}（允许 {ALLOWED_ABIS}）")
            validate_http_url(v["url"], f"{label}.url", ".apk")
            req(is_int(v["minSdk"]) and v["minSdk"] > 0, f"{label}.minSdk 必须是正整数")
            req(v["abi"] not in seen, f"{label}.abi 重复: {v['abi']}")
            seen.add(v["abi"])
            versions.add(v["version"])

    harmony = platforms.get("harmony")
    if harmony is not None:
        req(isinstance(harmony, dict) and set(harmony.keys()) == {"appId", "variants"},
            "platforms.harmony 必须是 {appId, variants} 对象")
        req(harmony["appId"] == HARMONY_APP_ID, f"platforms.harmony.appId 必须为 {HARMONY_APP_ID!r}")
        variants = harmony["variants"]
        req(isinstance(variants, list) and variants, "platforms.harmony.variants 必须是非空数组")
        seen_vc: set[int] = set()
        for i, v in enumerate(variants):
            label = f"platforms.harmony.variants[{i}]"
            _check_variant_common(v, HARMONY_VARIANT_KEYS, channel, label)
            validate_http_url(v["url"], f"{label}.url", ".hap")
            req(is_int(v["api"]) and v["api"] > 0, f"{label}.api 必须是正整数")
            req(v["versionCode"] not in seen_vc, f"{label}.versionCode 重复: {v['versionCode']}")
            seen_vc.add(v["versionCode"])
            versions.add(v["version"])

    req(len(versions) == 1, f"所有 variant 的 version 必须一致，实际 {sorted(versions)}")
    return obj


# ---------------------------------------------------------------- 签名 / 验签

def load_minisign_pubkey(path: Path) -> tuple[bytes, bytes]:
    """minisign.pub → (key_id8, raw_pub32)。算法字节必须是 legacy 'Ed'。"""
    try:
        lines = path.read_text(encoding="utf-8").replace("\r\n", "\n").replace("\r", "\n").split("\n")
    except OSError as e:
        raise OtaError(f"读公钥文件失败 {path}: {e}")
    if len(lines) < 2:
        raise OtaError(f"公钥文件格式非法（缺第 2 行）: {path}")
    try:
        raw = base64.b64decode(lines[1].strip(), validate=True)
    except Exception as e:
        raise OtaError(f"公钥第 2 行 base64 非法: {e}")
    if len(raw) != 42 or raw[:2] != b"Ed":
        raise OtaError(f"公钥格式非法（期望 42B 且算法 'Ed'）: alg={raw[:2]!r} len={len(raw)}")
    return raw[2:10], raw[10:42]


def parse_minisig_legacy(text: str, key_id8: bytes) -> bytes:
    """minisig（legacy -l）文本 → 64 字节 raw Ed25519 签名（第 2 行 base64 去掉 2B alg + 8B keyid）。"""
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    if len(lines) < 4:
        raise OtaError(f"minisig 文本行数不足: {len(lines)}")
    try:
        raw = base64.b64decode(lines[1].strip(), validate=True)
    except Exception as e:
        raise OtaError(f"minisig 第 2 行 base64 非法: {e}")
    if len(raw) != 74:
        raise OtaError(f"minisig 第 2 行解码长度应为 74，实际 {len(raw)}")
    if raw[:2] != b"Ed":
        raise OtaError(f"minisig 算法字节不是 legacy 'Ed'（得到 {raw[:2]!r}）：拒绝 prehashed ED/BLAKE2b")
    if raw[2:10] != key_id8:
        raise OtaError("minisig keyid 与公钥 keyid 不一致（私钥/公钥不配对？）")
    return raw[10:74]


def verify_raw_signature(pub_raw32: bytes, message: bytes, sig64: bytes) -> bool:
    """raw Ed25519 验签（与 core ring UnparsedPublicKey<ED25519> 同口径）。"""
    if len(pub_raw32) != 32 or len(sig64) != 64:
        return False
    try:
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
        from cryptography.exceptions import InvalidSignature
    except ImportError:
        try:
            from nacl.exceptions import BadSignatureError
            from nacl.signing import VerifyKey
        except ImportError as e:
            raise OtaError("缺少 Ed25519 校验库：需要 Python 包 cryptography 或 PyNaCl") from e
        try:
            VerifyKey(pub_raw32).verify(message, sig64)
            return True
        except BadSignatureError:
            return False
    try:
        Ed25519PublicKey.from_public_bytes(pub_raw32).verify(sig64, message)
        return True
    except InvalidSignature:
        return False


def sign_manifest_bytes(manifest_bytes: bytes, *, minisign: Path, secret_key: Path,
                        pubkey_file: Path, password_file: Path) -> tuple[bytes, bytes, bytes]:
    """对 manifest 原始字节做 minisign -S -l 签名 → (sig64, key_id8, pub_raw32)。"""
    key_id8, pub_raw32 = load_minisign_pubkey(pubkey_file)
    for p, name in ((minisign, "minisign"), (secret_key, "secret key"), (password_file, "password file")):
        if not p.is_file():
            raise OtaError(f"{name} 不存在: {p}")
    try:
        password = password_file.read_bytes().decode("utf-8").rstrip("\r\n")
    except OSError as e:
        raise OtaError(f"读口令文件失败: {e}")

    with tempfile.TemporaryDirectory(prefix="jmail-ota-sign-") as td:
        tmp_manifest = Path(td) / "manifest.json"
        tmp_sig = Path(td) / "manifest.json.minisig"
        tmp_manifest.write_bytes(manifest_bytes)
        r = subprocess.run(
            [str(minisign), "-S", "-l", "-s", str(secret_key), "-m", str(tmp_manifest), "-x", str(tmp_sig)],
            input=(password + "\n").encode("utf-8"), capture_output=True, timeout=120,
        )
        if r.returncode != 0 or not tmp_sig.is_file():
            err = (r.stderr or b"").decode("utf-8", "replace").strip()
            raise OtaError(f"minisign -S -l 失败 rc={r.returncode}: {err[:400]}")
        sig_text = tmp_sig.read_bytes().decode("utf-8")
        sig64 = parse_minisig_legacy(sig_text, key_id8)

        # 1) raw 直接验签（与移动端/core 同口径）
        if not verify_raw_signature(pub_raw32, manifest_bytes, sig64):
            raise OtaError("raw Ed25519 自验失败（抽取的 64B 签名对 manifest 原始字节不成立）")
        # 2) minisign -V（与现有 Windows 清单同路径）
        rv = subprocess.run(
            [str(minisign), "-V", "-p", str(pubkey_file), "-m", str(tmp_manifest), "-x", str(tmp_sig)],
            capture_output=True, timeout=120,
        )
        if rv.returncode != 0:
            err = (rv.stderr or b"").decode("utf-8", "replace").strip()
            raise OtaError(f"minisign -V 失败 rc={rv.returncode}: {err[:400]}")
    return sig64, key_id8, pub_raw32


# ---------------------------------------------------------------- 构建清单

def artifact_meta(path: Path) -> tuple[int, str]:
    if not path.is_file():
        raise OtaError(f"产物不存在: {path}")
    size = path.stat().st_size
    if size <= 0:
        raise OtaError(f"产物为空: {path}")
    return size, sha256_file(path)


def make_android_variant(path: Path, *, abi: str, version: str, version_code: int, url_base: str,
                         min_sdk: int, channel: str, min_version: str, notes: str,
                         published_at: str, rollout: int) -> dict:
    size, digest = artifact_meta(path)
    return {
        "abi": abi,
        "version": version,
        "versionCode": version_code,
        "url": url_base.rstrip("/") + "/" + path.name,
        "sha256": digest,
        "size": size,
        "minSdk": min_sdk,
        "channel": channel,
        "minVersion": min_version,
        "notes": notes,
        "publishedAt": published_at,
        "rolloutPercent": rollout,
    }


def make_harmony_variant(path: Path, *, version: str, version_code: int, url_base: str,
                         api: int, channel: str, min_version: str, notes: str,
                         published_at: str, rollout: int) -> dict:
    size, digest = artifact_meta(path)
    return {
        "version": version,
        "versionCode": version_code,
        "url": url_base.rstrip("/") + "/" + path.name,
        "sha256": digest,
        "size": size,
        "api": api,
        "channel": channel,
        "minVersion": min_version,
        "notes": notes,
        "publishedAt": published_at,
        "rolloutPercent": rollout,
    }


def serialize_manifest(obj: dict) -> bytes:
    text = json.dumps(obj, ensure_ascii=False, indent=2) + "\n"
    data = text.encode("utf-8")
    if b"\r" in data:
        raise OtaError("序列化结果含 CR，拒绝")
    if data.endswith(b"\n\n"):
        raise OtaError("序列化结果末尾多余空行，拒绝")
    return data


# ---------------------------------------------------------------- 网络回读

def _origin_base(base_url: str) -> str:
    parts = urlsplit(base_url)
    if parts.scheme not in ("http", "https") or not parts.netloc:
        raise OtaError(f"--base-url/--fetch-base 非法: {base_url!r}")
    return f"{parts.scheme}://{parts.netloc}"


def fetch_url_for(variant_url: str, fetch_base: str | None) -> str:
    """--fetch-base 仅用于本地/预发验证：把 variant url 的 scheme+host 替换为 fetch_base。"""
    if not fetch_base:
        return variant_url
    base = urlsplit(_origin_base(fetch_base) + "/")
    declared = urlsplit(variant_url)
    return urlunsplit((base.scheme, base.netloc, declared.path, declared.query, ""))


def http_open(url: str, method: str, timeout: int):
    headers = {
        "User-Agent": "Jmail-OTA-Verify/1",
        "Cache-Control": "no-cache",
        "Pragma": "no-cache",
        "Accept-Encoding": "identity",
    }
    r = urllib.request.Request(url, method=method, headers=headers)
    return urllib.request.urlopen(r, timeout=timeout)


def http_get_bytes(url: str, timeout: int) -> tuple[bytes, dict]:
    try:
        with http_open(url, "GET", timeout) as resp:
            status = resp.status
            body = resp.read()
            headers = {k.lower(): v for k, v in resp.headers.items()}
    except urllib.error.HTTPError as e:
        raise OtaError(f"GET {url} → HTTP {e.code}")
    except urllib.error.URLError as e:
        raise OtaError(f"GET {url} 失败: {e.reason}")
    if status != 200:
        raise OtaError(f"GET {url} → HTTP {status}（要求 200）")
    return body, headers


def check_artifact(v: dict, platform: str, fetch_base: str | None, timeout: int) -> list[str]:
    """HEAD 200 + GET 200 + size + sha256。返回错误列表（空 = PASS）。"""
    errs: list[str] = []
    url = v["url"]
    fetch = fetch_url_for(url, fetch_base)
    label = platform + ("/" + v["abi"] if "abi" in v else "/vc" + str(v["versionCode"]))
    expected_size = v["size"]
    expected_sha = v["sha256"]

    # 1) HEAD
    head_ok = False
    try:
        with http_open(fetch, "HEAD", timeout) as resp:
            status = resp.status
            cl = resp.headers.get("Content-Length")
        if status != 200:
            errs.append(f"{label}: HEAD {fetch} → HTTP {status}（要求 200）")
        elif cl is None or not cl.strip().isdigit():
            errs.append(f"{label}: HEAD {fetch} 缺 Content-Length")
        elif int(cl.strip()) != expected_size:
            errs.append(f"{label}: HEAD Content-Length={cl} ≠ 清单 size={expected_size}")
        else:
            head_ok = True
    except urllib.error.HTTPError as e:
        errs.append(f"{label}: HEAD {fetch} → HTTP {e.code}")
    except urllib.error.URLError as e:
        errs.append(f"{label}: HEAD {fetch} 失败: {e.reason}")

    # 2) GET（流式，全量 sha256；不落盘）
    get_ok = False
    total = 0
    digest = ""
    try:
        with http_open(fetch, "GET", timeout) as resp:
            status = resp.status
            h = hashlib.sha256()
            while True:
                chunk = resp.read(1 << 20)
                if not chunk:
                    break
                total += len(chunk)
                h.update(chunk)
            digest = h.hexdigest()
        if status != 200:
            errs.append(f"{label}: GET {fetch} → HTTP {status}（要求 200）")
        else:
            if total != expected_size:
                errs.append(f"{label}: GET 字节数 {total} ≠ 清单 size={expected_size}")
            if digest != expected_sha:
                errs.append(f"{label}: GET sha256 {digest} ≠ 清单 sha256={expected_sha}")
            if total == expected_size and digest == expected_sha:
                get_ok = True
    except urllib.error.HTTPError as e:
        errs.append(f"{label}: GET {fetch} → HTTP {e.code}")
    except urllib.error.URLError as e:
        errs.append(f"{label}: GET {fetch} 失败: {e.reason}")

    print(f"ARTIFACT {label} url={url} fetch={fetch} head={'200' if head_ok else 'FAIL'} "
          f"get={'200' if get_ok else 'FAIL'} bytes={total} sha256={digest or 'NA'} "
          f"RESULT={'PASS' if not errs else 'FAIL'}")
    return errs


def check_all_artifacts(manifest: dict, fetch_base: str | None, timeout: int) -> int:
    bad = 0
    platforms = manifest["platforms"]
    for platform in ("android", "harmony"):
        p = platforms.get(platform)
        if not p:
            continue
        for v in p["variants"]:
            errs = check_artifact(v, platform, fetch_base, timeout)
            for e in errs:
                print(f"ARTIFACT-ERROR {e}")
            bad += len(errs)
    return bad


# ---------------------------------------------------------------- 子命令

def resolve_version(args) -> str:
    if args.version:
        return args.version
    found: set[str] = set()
    for d in args.releases or []:
        m = re.match(r"^v([0-9]+\.[0-9]+\.[0-9]+)$", Path(d).name)
        if m:
            found.add(m.group(1))
    if len(found) != 1:
        raise OtaError("未给 --version，且无法从 --releases 目录名唯一推断版本（目录名应形如 v0.8.20）")
    return next(iter(found))


def find_release_artifact(dirs: list[Path], version: str, patterns: list[str], label: str) -> Path | None:
    hits: list[Path] = []
    for d in dirs:
        if not d.is_dir():
            raise OtaError(f"--releases 目录不存在: {d}")
        for pat in patterns:
            hits.extend(p for p in d.glob(pat.format(v=version)) if p.is_file())
    uniq = sorted(set(hits))
    if len(uniq) > 1:
        raise OtaError(f"{label} 在 --releases 目录中命中多个文件: {[str(p) for p in uniq]}")
    return uniq[0] if uniq else None


def cmd_build(args) -> int:
    rel_dirs = [Path(d) for d in (args.releases or [])]
    version = resolve_version(args)
    req(bool(VERSION_RE.match(version)), f"--version 格式非法: {version!r}")
    channel = args.channel
    notes = ""
    if args.notes_file:
        notes = Path(args.notes_file).read_text(encoding="utf-8")
    elif args.notes is not None:
        notes = args.notes

    def pick(explicit, patterns, label):
        if explicit:
            return Path(explicit)
        if rel_dirs:
            hit = find_release_artifact(rel_dirs, version, patterns, label)
            if hit:
                return hit
        return None

    apk64 = pick(args.apk64, ["Jmail-{v}-cn-arm64.apk", "Jmail-{v}*-arm64.apk"], "apk64")
    apkv7 = pick(args.apkv7, ["Jmail-{v}-cn-armv7.apk", "Jmail-{v}*-armv7.apk"], "apkv7")
    hap = pick(args.hap, ["Jmail-{v}-harmony-signed.hap", "Jmail-{v}*-harmony*.hap"], "hap")
    req(any([apk64, apkv7, hap]), "未提供任何产物（--apk64 / --apkv7 / --hap 或 --releases）")

    url_base = args.downloads_base.rstrip("/")
    parts = urlsplit(url_base)
    req(parts.scheme == "https" and parts.hostname in ALLOWED_HOSTS,
        f"--downloads-base 必须是白名单主机上的 https URL: {url_base!r}")

    min_version = args.min_version or version
    req(bool(VERSION_RE.match(min_version)), f"--min-version 格式非法: {min_version!r}")
    req(is_int(args.rollout_percent) and 0 <= args.rollout_percent <= 100,
        "--rollout-percent 必须在 0..100")
    generated_at = args.generated_at or now_iso()
    parse_iso8601(generated_at, "--generated-at")
    published_at = args.published_at or generated_at
    parse_iso8601(published_at, "--published-at")

    platforms: dict = {}
    if apk64 or apkv7:
        req(args.android_version_code is not None and args.android_version_code > 0,
            "有 Android 产物时必须给 --android-version-code（正整数）")
        variants = []
        for path, abi in ((apk64, "arm64-v8a"), (apkv7, "armeabi-v7a")):
            if path is None:
                continue
            req(path.suffix.lower() == ".apk", f"Android 产物必须是 .apk: {path}")
            variants.append(make_android_variant(
                path, abi=abi, version=version, version_code=args.android_version_code,
                url_base=url_base + "/", min_sdk=args.min_sdk, channel=channel,
                min_version=min_version, notes=notes, published_at=published_at,
                rollout=args.rollout_percent,
            ))
        platforms["android"] = {"appId": ANDROID_APP_ID, "variants": variants}
    if hap:
        req(args.harmony_version_code is not None and args.harmony_version_code > 0,
            "有 Harmony 产物时必须给 --harmony-version-code（正整数）")
        req(hap.suffix.lower() == ".hap", f"Harmony 产物必须是 .hap: {hap}")
        platforms["harmony"] = {"appId": HARMONY_APP_ID, "variants": [make_harmony_variant(
            hap, version=version, version_code=args.harmony_version_code,
            url_base=url_base + "/", api=args.api, channel=channel,
            min_version=min_version, notes=notes, published_at=published_at,
            rollout=args.rollout_percent,
        )]}

    manifest = {
        "schema": SCHEMA,
        "mobile": {"schema": SCHEMA, "channel": channel},
        "purpose": PURPOSE,
        "channel": channel,
        "generatedAt": generated_at,
        "platforms": platforms,
    }
    validate_manifest(manifest, expected_channel=channel)
    manifest_bytes = serialize_manifest(manifest)
    # 回读一遍字节级确定性：同一对象再次序列化必须逐字节相同
    if serialize_manifest(json.loads(manifest_bytes.decode("utf-8"))) != manifest_bytes:
        raise OtaError("清单序列化不稳定（二次序列化字节不一致）")
    if len(manifest_bytes) > 512 * 1024:
        raise OtaError("清单异常大（>512KiB），拒绝")

    pubkey_file = Path(args.pubkey_file)
    key_id8, pub_raw = load_minisign_pubkey(pubkey_file)
    if not args.allow_non_production_key:
        req(pub_raw.hex() == PROD_PUBKEY_HEX,
            f"公钥不是生产移动清单公钥（{pub_raw.hex()}）；本地测试请显式加 --allow-non-production-key")

    sig64, _, _ = sign_manifest_bytes(
        manifest_bytes, minisign=Path(args.minisign), secret_key=Path(args.secret_key),
        pubkey_file=pubkey_file, password_file=Path(args.password_file),
    )

    if args.out_dir:
        out_dir = Path(args.out_dir)
    else:
        out_dir = REPO_ROOT / "website" / "ota" / "mobile" / ("beta" if channel == "beta" else "")
    out_dir.mkdir(parents=True, exist_ok=True)
    manifest_out = out_dir / "manifest.json"
    sig_out = out_dir / "manifest.json.sig"
    # 原子落位（同目录 tmp + replace），sig 先于/与 manifest 同目录；binary 写避免 CRLF 改写
    tmp_m = out_dir / "manifest.json.tmp"
    tmp_s = out_dir / "manifest.json.sig.tmp"
    tmp_m.write_bytes(manifest_bytes)
    tmp_s.write_bytes(sig64)
    tmp_s.replace(sig_out)
    tmp_m.replace(manifest_out)

    # 落盘回读：字节一致 + raw 验签 + schema
    rb_m = manifest_out.read_bytes()
    rb_s = sig_out.read_bytes()
    if rb_m != manifest_bytes or rb_s != sig64:
        raise OtaError("落盘回读字节与签名不一致")
    if len(rb_s) != 64:
        raise OtaError(f"落盘 .sig 长度应为 64，实际 {len(rb_s)}")
    if not verify_raw_signature(pub_raw, rb_m, rb_s):
        raise OtaError("落盘回读 raw 验签失败")
    validate_manifest(json.loads(rb_m.decode("utf-8")), expected_channel=channel)

    print(f"MANIFEST_SHA256={sha256_bytes(rb_m)} BYTES={len(rb_m)}")
    print(f"SIG_SHA256={sha256_bytes(rb_s)} BYTES={len(rb_s)}")
    print(f"OUT_DIR={out_dir}")
    print(f"CHANNEL={channel} VERSION={version} VARIANTS="
          f"{sum(len(p['variants']) for p in platforms.values())}")
    print("OTA-MANIFEST-BUILD-RESULT=PASS")
    return 0


def _resolve_verify_pubkey(args) -> bytes:
    if args.pubkey_file:
        _, pub = load_minisign_pubkey(Path(args.pubkey_file))
        return pub
    if args.pubkey_hex:
        try:
            pub = bytes.fromhex(args.pubkey_hex.strip())
        except ValueError as e:
            raise OtaError(f"--pubkey-hex 不是合法 hex: {e}")
        if len(pub) != 32:
            raise OtaError(f"--pubkey-hex 必须是 32 字节: 实际 {len(pub)}")
        return pub
    return bytes.fromhex(PROD_PUBKEY_HEX)


def cmd_verify_local(args) -> int:
    manifest_path = Path(args.manifest)
    sig_path = Path(args.sig) if args.sig else Path(str(manifest_path) + ".sig")
    if not manifest_path.is_file():
        raise OtaError(f"清单不存在: {manifest_path}")
    if not sig_path.is_file():
        raise OtaError(f"签名不存在: {sig_path}")
    manifest_bytes = manifest_path.read_bytes()
    sig = sig_path.read_bytes()
    pub = _resolve_verify_pubkey(args)
    if len(sig) != 64:
        raise OtaError(f".sig 长度必须为 64 字节，实际 {len(sig)}")
    if not verify_raw_signature(pub, manifest_bytes, sig):
        raise OtaError("raw Ed25519 验签失败（manifest 原始字节 / .sig / 公钥 不匹配）")
    try:
        obj = json.loads(manifest_bytes.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as e:
        raise OtaError(f"签名通过但 JSON 解析失败: {e}")
    validate_manifest(obj, expected_channel=args.channel)
    ch = obj["channel"]
    print(f"MANIFEST_SHA256={sha256_bytes(manifest_bytes)} BYTES={len(manifest_bytes)} "
          f"SIG_SHA256={sha256_bytes(sig)} CHANNEL={ch}")
    print("OTA-MANIFEST-VERIFY-LOCAL-RESULT=PASS")
    return 0


def cmd_verify_artifacts(args) -> int:
    manifest_path = Path(args.manifest)
    sig_path = Path(args.sig) if args.sig else Path(str(manifest_path) + ".sig")
    if not manifest_path.is_file():
        raise OtaError(f"清单不存在: {manifest_path}")
    if not sig_path.is_file():
        raise OtaError(f"签名不存在: {sig_path}")
    manifest_bytes = manifest_path.read_bytes()
    sig = sig_path.read_bytes()
    pub = _resolve_verify_pubkey(args)
    if len(sig) != 64 or not verify_raw_signature(pub, manifest_bytes, sig):
        raise OtaError("本地清单 raw 验签失败，拒绝进入产物回读")
    obj = validate_manifest(json.loads(manifest_bytes.decode("utf-8")), expected_channel=args.channel)
    n = sum(len(p["variants"]) for p in obj["platforms"].values())
    bad = check_all_artifacts(obj, args.fetch_base, args.timeout)
    if bad:
        print(f"OTA-MANIFEST-ARTIFACTS-RESULT=FAIL errors={bad}")
        return 1
    print(f"OTA-MANIFEST-ARTIFACTS-RESULT=PASS variants={n}")
    return 0


def cmd_verify_online(args) -> int:
    pub = _resolve_verify_pubkey(args)
    base = args.base_url.rstrip("/")
    manifest_url = base + MANIFEST_PATHS[args.channel]
    sig_url = manifest_url + ".sig"
    manifest_bytes, m_headers = http_get_bytes(manifest_url, args.timeout)
    sig, s_headers = http_get_bytes(sig_url, args.timeout)
    if len(manifest_bytes) > 512 * 1024:
        raise OtaError(f"线上清单体积异常（{len(manifest_bytes)}B > 512KiB），拒绝")
    cc_m = m_headers.get("cache-control", "")
    cc_s = s_headers.get("cache-control", "")
    if "no-cache" not in cc_m.lower() and not args.allow_missing_no_cache:
        raise OtaError(f"线上清单缺 Cache-Control: no-cache（实际 {cc_m!r}）；按规范清单必须 no-cache")
    if "no-cache" not in cc_s.lower() and not args.allow_missing_no_cache:
        raise OtaError(f"线上 .sig 缺 Cache-Control: no-cache（实际 {cc_s!r}）")
    if len(sig) != 64:
        raise OtaError(f"线上 .sig 长度必须为 64 字节，实际 {len(sig)}")
    # 顺序硬约束：先 raw 验签，再解析
    if not verify_raw_signature(pub, manifest_bytes, sig):
        raise OtaError("线上清单 raw Ed25519 验签失败（可能 manifest/.sig 不同步、被篡改或公钥不符）")
    try:
        obj = json.loads(manifest_bytes.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as e:
        raise OtaError(f"签名通过但线上 JSON 解析失败: {e}")
    validate_manifest(obj, expected_channel=args.channel)

    if args.local_dir:
        ld = Path(args.local_dir)
        lm = (ld / "manifest.json").read_bytes()
        ls = (ld / "manifest.json.sig").read_bytes()
        if lm != manifest_bytes:
            raise OtaError("线上 manifest 原始字节与本地构建件不一致")
        if ls != sig:
            raise OtaError("线上 .sig 与本地构建件不一致")

    n = sum(len(p["variants"]) for p in obj["platforms"].values())
    bad = check_all_artifacts(obj, args.fetch_base, args.timeout)
    if bad:
        raise OtaError(f"清单已验签但产物回读失败 errors={bad}（发布硬序要求线上产物 200+sha256 对齐）")
    print(f"ONLINE_MANIFEST_URL={manifest_url}")
    print(f"MANIFEST_SHA256={sha256_bytes(manifest_bytes)} BYTES={len(manifest_bytes)} SIG_SHA256={sha256_bytes(sig)}")
    print(f"OTA-MANIFEST-ONLINE-RESULT=PASS channel={args.channel} variants={n}")
    return 0


# ---------------------------------------------------------------- CLI

def add_key_args(p: argparse.ArgumentParser, with_sig: bool) -> None:
    p.add_argument("--pubkey-hex", default=None, help=f"32B raw 公钥 hex（默认生产公钥 {PROD_PUBKEY_HEX}）")
    p.add_argument("--pubkey-file", default=None, help="minisign 公钥文件（优先于 --pubkey-hex；测试用）")


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description="Jmail 移动端 OTA manifest 生成/签名/回读（不执行上传）")
    sub = ap.add_subparsers(dest="cmd", required=True)

    b = sub.add_parser("build", help="生成并签名 manifest.json + manifest.json.sig")
    b.add_argument("--version", default=None, help="发布版本，如 0.8.20（缺省从 --releases 目录名推断）")
    b.add_argument("--android-version-code", type=int, default=None, help="Android versionCode（如 80200）")
    b.add_argument("--harmony-version-code", type=int, default=None, help="Harmony versionCode（如 33）")
    b.add_argument("--channel", choices=CHANNELS, default="stable")
    b.add_argument("--apk64", default=None, help="arm64-v8a APK 路径")
    b.add_argument("--apkv7", default=None, help="armeabi-v7a APK 路径")
    b.add_argument("--hap", default=None, help="Harmony HAP 路径")
    b.add_argument("--releases", action="append", default=[], help="发布归档目录（可多次；按 Jmail-<v>-*.apk/.hap 自动找产物）")
    b.add_argument("--notes", default=None, help="更新说明（字符串；与 --notes-file 二选一）")
    b.add_argument("--notes-file", default=None, help="更新说明 UTF-8 文本文件")
    b.add_argument("--min-version", default=None, help="允许直接升级的最低当前版本；缺省=本次 version")
    b.add_argument("--min-sdk", type=int, default=29)
    b.add_argument("--api", type=int, default=12, help="Harmony 最低兼容 API（缺省 12）")
    b.add_argument("--rollout-percent", type=int, default=100)
    b.add_argument("--generated-at", default=None, help="ISO8601 带时区；缺省=当前时刻 +08:00")
    b.add_argument("--published-at", default=None, help="ISO8601 带时区；缺省=generatedAt")
    b.add_argument("--downloads-base", default=DEFAULT_DOWNLOADS_BASE)
    b.add_argument("--out-dir", default=None, help="缺省 website/ota/mobile（beta 为 website/ota/mobile/beta）")
    b.add_argument("--minisign", default=str(DEFAULT_MINISIGN))
    b.add_argument("--secret-key", default=str(DEFAULT_SECRET_KEY))
    b.add_argument("--pubkey-file", default=str(DEFAULT_PUBKEY_FILE))
    b.add_argument("--password-file", default=str(DEFAULT_PASSWORD_FILE))
    b.add_argument("--allow-non-production-key", action="store_true",
                   help="仅本地测试：允许非生产公钥/私钥签发（生产发布禁止使用）")
    b.set_defaults(func=cmd_build)

    vl = sub.add_parser("verify-local", help="本地 raw 验签 + schema 校验")
    vl.add_argument("--manifest", required=True)
    vl.add_argument("--sig", default=None, help="缺省 <manifest>.sig")
    vl.add_argument("--channel", choices=CHANNELS, default=None)
    add_key_args(vl, True)
    vl.set_defaults(func=cmd_verify_local)

    va = sub.add_parser("verify-artifacts", help="校验清单内所有产物 URL：HEAD 200 + GET 200 + size + sha256（切清单前跑）")
    va.add_argument("--manifest", required=True)
    va.add_argument("--sig", default=None)
    va.add_argument("--channel", choices=CHANNELS, default=None)
    va.add_argument("--fetch-base", default=None, help="仅本地/预发验证：把产物 URL 的 scheme+host 替换为该 base")
    va.add_argument("--timeout", type=int, default=60)
    add_key_args(va, True)
    va.set_defaults(func=cmd_verify_artifacts)

    vo = sub.add_parser("verify-online", help="线上 manifest+sig 回读：raw 验签 → schema → 产物 200+sha256")
    vo.add_argument("--channel", choices=CHANNELS, default="stable")
    vo.add_argument("--base-url", default=DEFAULT_BASE_URL)
    vo.add_argument("--local-dir", default=None, help="可选：与本地构建的 manifest.json/.sig 做字节一致性比对")
    vo.add_argument("--fetch-base", default=None, help="仅本地/预发验证：把产物 URL 的 scheme+host 替换为该 base")
    vo.add_argument("--timeout", type=int, default=60)
    vo.add_argument("--allow-missing-no-cache", action="store_true",
                    help="仅排障用：允许线上清单缺 Cache-Control: no-cache（正式发布不得使用）")
    add_key_args(vo, True)
    vo.set_defaults(func=cmd_verify_online)
    return ap


def main(argv: list[str] | None = None) -> int:
    ap = build_parser()
    args = ap.parse_args(argv)
    try:
        return args.func(args)
    except OtaError as e:
        print(f"OTA-MANIFEST-ERROR {e}", file=sys.stderr)
        print("OTA-MANIFEST-RESULT=FAIL", file=sys.stderr)
        return 1
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        print(f"OTA-MANIFEST-ERROR IO/网络失败: {e}", file=sys.stderr)
        print("OTA-MANIFEST-RESULT=FAIL", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
