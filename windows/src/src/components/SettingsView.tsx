// 设置中心（开发阶段 相关改进 重构：单页平铺 → 分类 Tab 式；**满宽**消除右侧空白）。
// 五类：常用（主题/语言/布局 + 在线升级）/ 账号 / 写邮件 / 网络 / 高级。
// 开发阶段 相关改进 扩展至七类：+ 过滤规则（RulesView）+ 安全（Windows Hello 预留）；
// 常用 Tab 增自定义主题色卡与智能通知卡。
// 开关持久化 data\ui-config.json；系统级项：代理三按钮 开发阶段 相关改进
// 已实装（ProxyCard → core 门面 proxy_*，持久化 data\proxy.json）；相关改进
// 升级三件套随 开发阶段 交付。
// 相关改进：全部提示文案 i18n 三语（零硬编码用户可见英文）。
import React from "react";
import { useT, type Lang } from "../i18n";
import { TOOLBAR_POOL } from "../api/types";
import { ConfirmDialog } from "./ConfirmDialog";
import { api } from "../api/client";
import {
  checkForUpdateShared,
  setAutoUpdateEnabled,
  startUpgrade,
  useUpdateBanner,
  useUpgradeState,
} from "../updateBanner";
import { upgradeProgressView } from "../updateLogic";
import { getDeviceId, useStore, VIP_DEVICE_LIMIT } from "../store";
import { applyTokensToDom, getCustomPrimary, primaryPalette, setCustomPrimary } from "../tokens";
import { RulesView } from "./RulesView";

const TOOLBAR_LABEL: Record<string, string> = {
  receive: "toolbar.receive",
  receiveAll: "toolbar.receiveAll",
  compose: "toolbar.compose",
  reply: "toolbar.reply",
  replyAll: "toolbar.replyAll",
  forward: "toolbar.forward",
  delete: "toolbar.delete",
  junk: "toolbar.junk",
  searchFocus: "toolbar.searchFocus",
  // 开发阶段 P1-④/附带⑧：补齐 6 个缺失动作的 i18n key（原 t(undefined) 英文 key 直显）
  send: "toolbar.send",
  print: "toolbar.print",
  moveTo: "toolbar.moveTo",
  starred: "toolbar.starred",
  markRead: "toolbar.markRead",
  markUnread: "toolbar.markUnread",
};

type Tab = "general" | "accounts" | "rules" | "compose" | "network" | "security" | "advanced";

interface LatestRelease {
  version: string;
  notes: string;
  url: string;
  /** 开发阶段 设计决策：低于清单 min_version 强更线 → 稍后/忽略隐藏（升级动线不可关闭） */
  forced: boolean;
  minVersion: string;
}

function move<T>(arr: T[], from: number, to: number): T[] {
  if (to < 0 || to >= arr.length) return arr;
  const next = [...arr];
  const [x] = next.splice(from, 1);
  next.splice(to, 0, x);
  return next;
}

/** 开发阶段 开发阶段#2：便携主密码三选一卡（高级 Tab）——
 * dpapi 态：设置主密码（→ portable，重启后解锁窗）/ 切「不保存凭据」（强确认）；
 * portable 态：修改主密码（旧密码验证）/ 切回安装模式；
 * ephemeral 态：切回安装模式提示。
 * 模式切换 = secrets.enc 重包装 + ui-config credMode 落盘，重启生效；
 * 改密即时生效。「记得我」= 解锁窗会话级（进程内存）。 */
function MasterPasswordCard() {
  const t = useT();
  const s = useStore();
  const mode = s.masterMode;
  React.useEffect(() => {
    if (!s.masterMode) void s.refreshMasterMode();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const [newPw, setNewPw] = React.useState("");
  const [newPw2, setNewPw2] = React.useState("");
  const [oldPw, setOldPw] = React.useState("");
  const [chgOld, setChgOld] = React.useState("");
  const [chgNew, setChgNew] = React.useState("");
  const [chgNew2, setChgNew2] = React.useState("");
  const [busy, setBusy] = React.useState(false);
  const [ephArmed, setEphArmed] = React.useState(false);
  const [err, setErr] = React.useState("");
  const done = (key: string) => {
    s.showToast(key);
    setErr("");
    setNewPw("");
    setNewPw2("");
    setOldPw("");
    setChgOld("");
    setChgNew("");
    setChgNew2("");
    void s.refreshMasterMode();
  };
  const fail = (e: unknown) => {
    setErr(String(e).slice(0, 160));
  };
  const doSet = async () => {
    if (newPw !== newPw2) {
      setErr(t("master.mismatch"));
      return;
    }
    setBusy(true);
    try {
      await api.masterPasswordSet(newPw);
      done("master.setOk");
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const doChange = async () => {
    if (chgNew !== chgNew2) {
      setErr(t("master.mismatch"));
      return;
    }
    setBusy(true);
    try {
      await api.masterPasswordChange(chgOld, chgNew);
      done("master.changeOk");
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const doRemove = async () => {
    setBusy(true);
    try {
      await api.masterPasswordRemove(oldPw);
      done("master.removeOk");
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const goEphemeral = async () => {
    // 双击确认（强提示：内存库重启即弃）
    if (!ephArmed) {
      setEphArmed(true);
      return;
    }
    setEphArmed(false);
    await s.saveUiPatch({ credMode: "ephemeral" });
    s.showToast("master.restartNeeded");
  };
  const goDpapi = async () => {
    await s.saveUiPatch({ credMode: "dpapi" });
    s.showToast("master.restartNeeded");
  };
  const modeLabel =
    mode === "portable-master-password"
      ? t("master.modePortable")
      : mode === "ephemeral"
        ? t("master.modeEphemeral")
        : mode === "windows-dpapi"
          ? t("master.modeDpapi")
          : "—";
  return (
    <div className="card">
      <h3>{t("master.title")}</h3>
      <div className="rowline">
        <span className="label">{t("master.mode")}</span>
        <span className="mp-modechip">{modeLabel}</span>
      </div>
      {mode === "windows-dpapi" && (
        <>
          <div className="rowline">
            <span className="label">{t("master.setLabel")}</span>
            <input
              className="mp-input"
              type="password"
              placeholder={t("master.newPw")}
              value={newPw}
              onChange={(e) => setNewPw(e.target.value)}
            />
            <input
              className="mp-input"
              type="password"
              placeholder={t("master.confirmPw")}
              value={newPw2}
              onChange={(e) => setNewPw2(e.target.value)}
            />
            <button className="primary" disabled={busy || !newPw} onClick={() => void doSet()}>
              {t("master.setBtn")}
            </button>
          </div>
          <div className="rowline">
            <span className="label">{t("master.ephLabel")}</span>
            <button className={ephArmed ? "primary" : ""} onClick={() => void goEphemeral()}>
              {ephArmed ? t("master.ephConfirm") : t("master.ephBtn")}
            </button>
          </div>
          <div className="muted" style={{ marginTop: 4 }}>
            {t("master.dpapiHint")}
          </div>
        </>
      )}
      {mode === "portable-master-password" && (
        <>
          <div className="rowline">
            <span className="label">{t("master.changeLabel")}</span>
            <input
              className="mp-input"
              type="password"
              placeholder={t("master.oldPw")}
              value={chgOld}
              onChange={(e) => setChgOld(e.target.value)}
            />
            <input
              className="mp-input"
              type="password"
              placeholder={t("master.newPw")}
              value={chgNew}
              onChange={(e) => setChgNew(e.target.value)}
            />
            <input
              className="mp-input"
              type="password"
              placeholder={t("master.confirmPw")}
              value={chgNew2}
              onChange={(e) => setChgNew2(e.target.value)}
            />
            <button className="primary" disabled={busy || !chgOld} onClick={() => void doChange()}>
              {t("master.changeBtn")}
            </button>
          </div>
          <div className="rowline">
            <span className="label">{t("master.backLabel")}</span>
            <input
              className="mp-input"
              type="password"
              placeholder={t("master.oldPw")}
              value={oldPw}
              onChange={(e) => setOldPw(e.target.value)}
            />
            <button disabled={busy || !oldPw} onClick={() => void doRemove()}>
              {t("master.backBtn")}
            </button>
          </div>
          <div className="muted" style={{ marginTop: 4 }}>
            {t("master.portableHint")}
          </div>
        </>
      )}
      {mode === "ephemeral" && (
        <>
          <div className="rowline">
            <span className="label">{t("master.backLabel")}</span>
            <button className="primary" onClick={() => void goDpapi()}>
              {t("master.backBtn")}
            </button>
          </div>
          <div className="muted" style={{ marginTop: 4 }}>
            {t("master.ephHint")}
          </div>
        </>
      )}
      {err && (
        <div className="muted" style={{ marginTop: 4, color: "var(--c-danger)" }}>
          {err}
        </div>
      )}
    </div>
  );
}

/** 开发阶段（相关改进）：网络 Tab 代理卡——三按钮（不使用/系统代理/自定义）
 * 从占位变可用：自定义展开表单（SOCKS5/HTTP + 地址端口 + 可选凭据）+ 保存
 * （proxy.json 持久化，门面即时生效）+ 测试连接（真实走当前代理探测 TLS+IMAP
 * 问候）+ 状态三色提示（成功/失败/中性）。数据面 = core 门面 proxy_* 用例。 */
type ProxyModeT = "none" | "system" | "custom";
interface ProxyConfigJson {
  mode: ProxyModeT;
  custom: null | {
    kind: string;
    host: string;
    port: number;
    username?: string | null;
    password?: string | null;
  };
}
interface ProxyStatusJson {
  mode: string;
  resolved: string | null;
  systemRaw: string | null;
}
interface ProxyTestJson {
  ok: boolean;
  proxy: string;
  target: string;
  tls: boolean;
  detail: string;
}

function ProxyCard() {
  const t = useT();
  const [mode, setMode] = React.useState<ProxyModeT>("none");
  const [kind, setKind] = React.useState<"socks5" | "http">("socks5");
  const [host, setHost] = React.useState("");
  const [port, setPort] = React.useState("1080");
  const [username, setUsername] = React.useState("");
  const [password, setPassword] = React.useState("");
  const [status, setStatus] = React.useState<ProxyStatusJson | null>(null);
  const [busy, setBusy] = React.useState(false);
  const [applied, setApplied] = React.useState(false);
  const [err, setErr] = React.useState("");
  const [testState, setTestState] = React.useState<"idle" | "testing" | "ok" | "fail">("idle");
  const [testDetail, setTestDetail] = React.useState("");

  const refreshStatus = React.useCallback(async () => {
    try {
      setStatus(JSON.parse(await api.proxyStatus()) as ProxyStatusJson);
    } catch {
      setStatus(null);
    }
  }, []);

  React.useEffect(() => {
    void (async () => {
      try {
        const cfg = JSON.parse(await api.proxyConfigGet()) as ProxyConfigJson;
        const m = cfg.mode === "system" || cfg.mode === "custom" ? cfg.mode : "none";
        setMode(m);
        if (m === "custom" && cfg.custom) {
          setKind(cfg.custom.kind === "http" ? "http" : "socks5");
          setHost(cfg.custom.host ?? "");
          setPort(String(cfg.custom.port ?? 1080));
          setUsername(cfg.custom.username ?? "");
          setPassword(cfg.custom.password ?? "");
        }
      } catch {
        /* 无配置 → 默认直连 */
      }
      await refreshStatus();
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const formValid =
    mode !== "custom" || (host.trim().length > 0 && /^\d+$/.test(port) && +port >= 1 && +port <= 65535);

  async function apply() {
    setErr("");
    if (mode === "custom") {
      if (host.trim().length === 0) {
        setErr(t("network.proxyErrHost"));
        return;
      }
      if (!/^\d+$/.test(port) || +port < 1 || +port > 65535) {
        setErr(t("network.proxyErrPort"));
        return;
      }
    }
    setBusy(true);
    try {
      await api.proxyConfigSet(
        mode,
        kind,
        host.trim(),
        mode === "custom" ? +port : 0,
        username.trim() || null,
        password || null,
      );
      setApplied(true);
      window.setTimeout(() => setApplied(false), 2500);
      await refreshStatus();
    } catch (e) {
      setErr(String(e));
    }
    setBusy(false);
  }

  async function doTest() {
    setTestState("testing");
    setTestDetail("");
    try {
      const r = JSON.parse(await api.proxyConfigTest()) as ProxyTestJson;
      setTestState(r.ok ? "ok" : "fail");
      setTestDetail(r.detail || (r.ok ? "OK" : "FAIL"));
    } catch (e) {
      setTestState("fail");
      setTestDetail(String(e));
    }
  }

  const cur =
    mode === "none"
      ? t("network.proxyNone")
      : mode === "system"
        ? status?.resolved || t("network.proxySystemNone")
        : status?.resolved || `${kind === "http" ? t("network.kindHttp") : t("network.kindSocks5")} ${host}:${port}`;

  return (
    <div className="card">
      <h3>{t("settings.tabNetwork")}</h3>
      <div className="rowline">
        <span className="label">{t("network.proxy")}</span>
        <button
          className={mode === "none" ? "primary" : ""}
          disabled={busy}
          onClick={() => setMode("none")}
        >
          {t("network.proxyNone")}
        </button>
        <button
          className={mode === "system" ? "primary" : ""}
          disabled={busy}
          onClick={() => setMode("system")}
        >
          {t("network.proxySystem")}
        </button>
        <button
          className={mode === "custom" ? "primary" : ""}
          disabled={busy}
          onClick={() => setMode("custom")}
        >
          {t("network.proxyCustom")}
        </button>
      </div>

      {mode === "custom" && (
        <div style={{ marginTop: 10, display: "flex", flexDirection: "column", gap: 8 }}>
          <div className="rowline">
            <span className="label">{t("network.proxyKind")}</span>
            <button className={kind === "socks5" ? "primary" : ""} onClick={() => setKind("socks5")}>
              {t("network.kindSocks5")}
            </button>
            <button className={kind === "http" ? "primary" : ""} onClick={() => setKind("http")}>
              {t("network.kindHttp")}
            </button>
          </div>
          <div className="rowline">
            <span className="label">{t("network.proxyAddr")}</span>
            <input
              value={host}
              onChange={(e) => setHost(e.target.value)}
              placeholder={t("network.proxyAddrHint")}
              style={{ flex: 1, maxWidth: 260 }}
              disabled={busy}
            />
            <span className="label" style={{ marginLeft: 12 }}>
              {t("network.proxyPort")}
            </span>
            <input
              value={port}
              onChange={(e) => setPort(e.target.value)}
              inputMode="numeric"
              style={{ width: 90 }}
              disabled={busy}
            />
          </div>
          <div className="rowline">
            <span className="label">{t("network.proxyUser")}</span>
            <input
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              style={{ flex: 1, maxWidth: 200 }}
              disabled={busy}
              autoComplete="off"
            />
            <span className="label" style={{ marginLeft: 12 }}>
              {t("network.proxyPass")}
            </span>
            <input
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              type="password"
              style={{ flex: 1, maxWidth: 200 }}
              disabled={busy}
              autoComplete="new-password"
            />
          </div>
        </div>
      )}

      <div className="rowline" style={{ marginTop: 12 }}>
        <button className="primary" disabled={busy || !formValid} onClick={() => void apply()}>
          {t("network.proxyApply")}
        </button>
        <button disabled={busy || testState === "testing"} onClick={() => void doTest()}>
          {testState === "testing" ? t("network.proxyTesting") : t("network.proxyTest")}
        </button>
        {applied && <span style={{ color: "var(--c-success)" }}>{t("network.proxyApplied")}</span>}
        {err && <span style={{ color: "var(--c-danger)" }}>{err}</span>}
      </div>

      {/* 状态行（三色：resolved 成功绿 / 测试失败红 / 中性灰） */}
      <div className="muted" style={{ marginTop: 8 }}>
        {t("network.proxyCurrent", { v: cur })}
        {mode === "system" && status?.systemRaw && (
          <> · {t("network.proxySystemRaw", { v: status.systemRaw })}</>
        )}
      </div>
      {testState === "ok" && (
        <div className="muted testline" style={{ marginTop: 4, color: "var(--c-success)" }}>
          ✔ {testDetail}
        </div>
      )}
      {testState === "fail" && (
        <div className="muted testline" style={{ marginTop: 4, color: "var(--c-danger)" }}>
          ✘ {testDetail}
        </div>
      )}
      <div className="muted" style={{ marginTop: 4 }}>
        {t("network.proxyNote")}
      </div>
    </div>
  );
}

/** 开发阶段 相关改进：自定义主题色卡（设置→外观）——预设 6 色板 + 自定义 color picker；
 * 选中即覆盖 --c-primary 系（applyTokensToDom 重注入）+ localStorage 持久化
 * （tokens.ts customPrimary），预览即时生效。 */
function CustomColorCard() {  const t = useT();
  const s = useStore();
  const [cur, setCur] = React.useState<string | null>(() => getCustomPrimary());
  const apply = (hex: string | null) => {
    setCustomPrimary(hex);
    setCur(hex);
    applyTokensToDom(s.theme); // 立即生效（重注入后覆盖）
  };
  return (
    <div className="card">
      <h3>{t("color.title")}</h3>
      <div className="rowline">
        <span className="label">{t("color.primaryLabel")}</span>
        <div className="color-swatches">
          {primaryPalette.map((c) => (
            <button
              key={c}
              className={`color-swatch ${cur === c ? "active" : ""}`}
              style={{ background: c }}
              title={c}
              aria-label={`${t("color.primaryLabel")} ${c}`}
              onClick={() => apply(c)}
            />
          ))}
          {/* 自定义 picker（原生 color input；无 pick 时不重置） */}
          <input
            type="color"
            className="color-swatch-custom"
            value={cur ?? "#2563eb"}
            aria-label={t("color.custom")}
            title={t("color.custom")}
            onChange={(e) => apply(e.target.value)}
          />
        </div>
        {cur && (
          <button onClick={() => apply(null)}>{t("color.reset")}</button>
        )}
      </div>
      <div className="muted" style={{ marginTop: 4 }}>
        {t("color.hint")}
      </div>
    </div>
  );
}

/** 开发阶段 相关改进：智能通知卡（设置→常用）——新邮件系统通知开关（默认开）。
 * 探测：浏览器 Notification API（WebView2 支持）；Tauri notification plugin
 * 属 开发阶段 出局项，前端 Notification API 为正式兜底通道（报告已标注）。 */
function NotifyCard() {
  const t = useT();
  const s = useStore();
  const [support, setSupport] = React.useState<"granted" | "denied" | "default" | "none">("none");
  React.useEffect(() => {
    if (!("Notification" in window)) setSupport("none");
    else setSupport(Notification.permission);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const toggle = () => {
    void s.setNotifyOn(!s.notifyOn);
    // 首开即请求权限（点开关触发系统授权弹窗，避免首轮同步才弹）
    if (!s.notifyOn && "Notification" in window && Notification.permission === "default") {
      void Notification.requestPermission().then(() => setSupport(Notification.permission));
    }
  };
  return (
    <div className="card">
      <h3>{t("notify.title")}</h3>
      <div className="rowline">
        <span className="label">{t("notify.enable")}</span>
        {/* 开发阶段 B3：统一开关形态（button.switch + knob，相关改进⑫ 同款） */}
        <button
          className={`switch ${s.notifyOn ? "on" : ""}`}
          role="switch"
          aria-checked={s.notifyOn}
          aria-label={t("notify.enable")}
          onClick={toggle}
          disabled={support === "none"}
        >
          <span className="knob" />
        </button>
        <span className="kv" style={{ fontSize: "var(--fs-xs)" }}>
          {s.notifyOn ? t("advanced.on") : t("advanced.off")}
        </span>
      </div>
      <div className="muted" style={{ marginTop: 4 }}>
        {support === "none"
          ? t("notify.unavailable")
          : support === "denied"
            ? t("notify.denied")
            : t("notify.note")}
      </div>
    </div>
  );
}

/** 开发阶段 接线（相关改进 P3⑧）：安全卡（设置→安全）——Windows Hello 解锁（壳命令已交付）。
 * 可用性探测 = 壳侧 hello_probe（WinRT UserConsentVerifier 认证中心）+ WebAuthn
 * 平台认证器兜底；解锁窗 Hello 按钮已接线 hello_unlock（验证通过 → 壳侧解锁链）。 */
function SecurityCard() {
  const t = useT();
  const s = useStore();
  const [avail, setAvail] = React.useState<boolean | null>(null); // null = 探测中
  const [on, setOn] = React.useState(() => localStorage.getItem("jmail.helloUnlock") === "1");
  React.useEffect(() => {
    // 开发阶段：优先壳侧 WinRT 探测（权威通道）；失败回退 WebAuthn 平台认证器探测
    void api
      .helloProbe()
      .then((ok) => setAvail(ok))
      .catch(() => {
        const pk = (
          window as unknown as {
            PublicKeyCredential?: {
              isUserVerifyingPlatformAuthenticatorAvailable?: () => Promise<boolean>;
            };
          }
        ).PublicKeyCredential;
        if (pk?.isUserVerifyingPlatformAuthenticatorAvailable) {
          pk.isUserVerifyingPlatformAuthenticatorAvailable()
            .then(setAvail)
            .catch(() => setAvail(false));
        } else {
          setAvail(false);
        }
      });
  }, []);
  const toggle = () => {
    const next = !on;
    setOn(next);
    localStorage.setItem("jmail.helloUnlock", next ? "1" : "0");
    void s.saveUiPatch({ helloUnlock: next });
    s.showToast(next ? "hello.enabledToast" : "hello.disabledToast");
  };
  return (
    <div className="card">
      <h3>{t("hello.title")}</h3>
      <div className="rowline">
        <span className="label">{t("hello.enable")}</span>
        {avail === null ? (
          <span className="muted">{t("hello.probing")}</span>
        ) : (
          <button className={on && avail ? "primary" : ""} disabled={!avail} onClick={toggle}>
            {on ? t("advanced.on") : t("advanced.off")}
          </button>
        )}
      </div>
      <div className="muted" style={{ marginTop: 4 }}>
        {avail === false ? t("hello.unavailable") : avail === true ? t("hello.available") : ""}
      </div>
      <div className="muted" style={{ marginTop: 4 }}>
        {t("hello.boundaryNote")}
      </div>
    </div>
  );
}

/** 开发阶段 接线（相关改进 P3⑦）：OpenPGP 管理卡（设置→安全）——最小版：
 * 本人密钥对生成（公钥自动入库 = 指纹跨会话可显）+ 公钥导入/导出/删除 +
 * 我的指纹展示；联系人↔密钥自动关联（Autocrypt 链路）标注待扩展。 */
function PgpCard() {
  const t = useT();
  const s = useStore();
  const [genEmail, setGenEmail] = React.useState("");
  const [genName, setGenName] = React.useState("");
  const [genPass, setGenPass] = React.useState("");
  const [genBusy, setGenBusy] = React.useState(false);
  const [genErr, setGenErr] = React.useState("");
  const [myFp, setMyFp] = React.useState<string | null>(null);
  const [impEmail, setImpEmail] = React.useState("");
  const [impArmor, setImpArmor] = React.useState("");
  const [confirmEmail, setConfirmEmail] = React.useState<string | null>(null);
  const loaded = React.useRef(false);
  React.useEffect(() => {
    if (loaded.current) return;
    loaded.current = true;
    // 预填本人邮箱（当前账号）；密钥列表加载
    const acc = s.accounts.find((a) => a.id === (s.selectedAccountId ?? s.accounts[0]?.id));
    if (acc) setGenEmail(acc.email);
    void s.loadPgpKeys();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  // 我的指纹 = 与当前账号邮箱同址的已入库公钥（生成时自动导入保证存在）
  React.useEffect(() => {
    const acc = s.accounts.find((a) => a.id === (s.selectedAccountId ?? s.accounts[0]?.id));
    const mine = acc ? s.pgpKeys.find((k) => k.email === acc.email.toLowerCase()) : null;
    setMyFp(mine?.fingerprint ?? null);
  }, [s.pgpKeys, s.accounts, s.selectedAccountId]);

  const saveArmor = async (filename: string, content: string) => {
    try {
      const path = await api.attachmentSavePath(filename);
      if (!path) return;
      await api.writeTextFile(path, content);
      s.showToast("pgp.savedToast");
    } catch (e) {
      s.showError(e);
    }
  };

  const doGenerate = async () => {
    setGenErr("");
    const email = genEmail.trim().toLowerCase();
    if (!email.includes("@")) {
      setGenErr(t("pgp.needEmail"));
      return;
    }
    if (genPass.length < 8) {
      setGenErr(t("pgp.needPass"));
      return;
    }
    setGenBusy(true);
    try {
      const kp = await api.pgpGenerateKeypair(email, genName.trim(), genPass);
      // 公钥入库（TOFU upsert）→「我的指纹」跨会话可显
      await api.pgpImportPublicKey(email, kp.publicArmored, "manual");
      setMyFp(kp.fingerprint);
      await s.loadPgpKeys();
      s.showToast("pgp.generatedToast");
      // 私钥备份引导：立即弹保存对话框（仅本次可见，core 不落库）
      await saveArmor(`jmail-secret-${email}.asc`, kp.secretArmored);
      setGenPass("");
    } catch (e) {
      setGenErr(String(e).slice(0, 120));
    } finally {
      setGenBusy(false);
    }
  };

  const doImport = async () => {
    setGenErr("");
    const email = impEmail.trim().toLowerCase();
    if (!email.includes("@") || !impArmor.trim()) {
      setGenErr(t("pgp.needEmail"));
      return;
    }
    try {
      await api.pgpImportPublicKey(email, impArmor, "manual");
      setImpArmor("");
      await s.loadPgpKeys();
      s.showToast("pgp.importedToast");
    } catch (e) {
      setGenErr(String(e).slice(0, 120));
    }
  };

  const fpFmt = (fp: string) =>
    fp.length === 40 ? (fp.toUpperCase().match(/.{1,4}/g) ?? []).join(" ") : fp;

  return (
    <div className="card">
      <h3>{t("pgp.title")}</h3>
      <div className="muted" style={{ marginBottom: 8 }}>{t("pgp.hint")}</div>
      {myFp && (
        <div className="rowline">
          <span className="label">{t("pgp.myFingerprint")}</span>
          <code className="pgp-fingerprint">{fpFmt(myFp)}</code>
        </div>
      )}
      <div className="rule-form" style={{ marginTop: 8 }}>
        <h4>{t("pgp.generate")}</h4>
        <div className="rule-cond">
          <span className="label">{t("pgp.emailLabel")}</span>
          <input value={genEmail} onChange={(e) => setGenEmail(e.target.value)} style={{ flex: 1 }} />
        </div>
        <div className="rule-cond">
          <span className="label">{t("pgp.nameLabel")}</span>
          <input value={genName} onChange={(e) => setGenName(e.target.value)} style={{ flex: 1 }} />
        </div>
        <div className="rule-cond">
          <span className="label">{t("pgp.passLabel")}</span>
          <input
            type="password"
            value={genPass}
            onChange={(e) => setGenPass(e.target.value)}
            placeholder={t("pgp.passPlaceholder")}
            style={{ flex: 1 }}
          />
        </div>
        <div className="muted">{t("pgp.secretNote")}</div>
        {genErr && <div className="muted" style={{ color: "var(--c-danger)" }}>{genErr}</div>}
        <div style={{ display: "flex", gap: 8, marginTop: 4 }}>
          <button className="primary" disabled={genBusy} onClick={() => void doGenerate()}>
            {genBusy ? "…" : t("pgp.generateBtn")}
          </button>
        </div>
      </div>
      <div className="rule-form" style={{ marginTop: 12 }}>
        <h4>{t("pgp.import")}</h4>
        <div className="rule-cond">
          <span className="label">{t("pgp.emailLabel")}</span>
          <input value={impEmail} onChange={(e) => setImpEmail(e.target.value)} style={{ flex: 1 }} />
        </div>
        <textarea
          value={impArmor}
          onChange={(e) => setImpArmor(e.target.value)}
          rows={4}
          placeholder={"-----BEGIN PGP PUBLIC KEY BLOCK-----"}
          style={{ width: "100%", fontFamily: "monospace", fontSize: "var(--fs-xs)" }}
        />
        <div style={{ display: "flex", gap: 8, marginTop: 4 }}>
          <button onClick={() => void doImport()} disabled={!impArmor.trim()}>
            {t("pgp.importBtn")}
          </button>
        </div>
      </div>
      <h4 style={{ marginTop: 12 }}>{t("pgp.keysTitle")}</h4>
      {s.pgpKeys.length === 0 && <div className="muted">{t("pgp.empty")}</div>}
      {s.pgpKeys.map((k) => (
        <div className="rule-row" key={k.id}>
          <b>{k.email}</b>
          <code className="pgp-fingerprint" title={k.fingerprint.toUpperCase()}>
            {fpFmt(k.fingerprint)}
          </code>
          <span className="muted">{k.source === "autocrypt" ? "Autocrypt" : t("pgp.sourceManual")}</span>
          <span style={{ flex: 1 }} />
          <button
            className="mini"
            onClick={() =>
              void saveArmor(
                `jmail-public-${k.email}.asc`,
                k.keyArmored,
              )
            }
          >
            {t("pgp.export")}
          </button>
          {confirmEmail === k.email ? (
            <>
              <button
                className="mini"
                onClick={() => {
                  void api
                    .pgpDeleteKey(k.email)
                    .then(() => s.loadPgpKeys())
                    .catch((e) => s.showError(e));
                  setConfirmEmail(null);
                }}
              >
                {t("rules.confirmDelete")}
              </button>
              <button className="mini" onClick={() => setConfirmEmail(null)}>
                {t("rules.cancel")}
              </button>
            </>
          ) : (
            <button className="mini" onClick={() => setConfirmEmail(k.email)}>
              {t("rules.delete")}
            </button>
          )}
        </div>
      ))}
      <div className="muted" style={{ marginTop: 6 }}>⏳ {t("pgp.pendingContactLink")}</div>
    </div>
  );
}

/** 开发阶段 接线（相关改进 P3⑨）：设备管理卡（设置→安全）——当前设备注册/心跳 +
 * 设备清单（名称/最近活跃/状态）+ 手动下线 + 被挤下线提示；上限 5 台。 */
function DevicesCard() {
  const t = useT();
  const s = useStore();
  const accountId = s.selectedAccountId ?? s.accounts[0]?.id ?? null;
  const [confirmId, setConfirmId] = React.useState<string | null>(null);
  React.useEffect(() => {
    if (accountId == null) return;
    // 注册/心跳 + 清单（upsert 刷 last_seen；挤下线经 store toast 提示）
    void s.loadDevices(accountId, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [accountId]);

  const fmtTime = (ms: number): string => {
    const d = new Date(ms);
    const p = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
  };

  if (accountId == null) {
    return (
      <div className="card">
        <h3>{t("devices.title")}</h3>
        <div className="muted">{t("devices.needAccount")}</div>
      </div>
    );
  }
  const myId = getDeviceId();
  return (
    <div className="card">
      <h3>{t("devices.title")}</h3>
      <div className="muted" style={{ marginBottom: 8 }}>
        {t("devices.hint", { n: VIP_DEVICE_LIMIT })}
      </div>
      {s.devicesUnregistered && (
        <div className="rule-row" role="status">
          <span className="muted">{t("devices.unregistered")}</span>
          <span style={{ flex: 1 }} />
          <button
            className="mini"
            disabled={s.devicesLoading}
            onClick={() => void s.loadDevices(accountId, true)}
          >
            {t("devices.reregister")}
          </button>
        </div>
      )}
      {s.devicesLoading && s.devices.length === 0 && (
        <div className="empty-pane"><span className="spin" /></div>
      )}
      {!s.devicesLoading && !s.devicesUnregistered && s.devices.length === 0 && (
        <div className="muted">{t("devices.empty")}</div>
      )}
      {s.devices.map((d) => (
        <div className="rule-row" key={d.id}>
          <b className={d.isActive ? "" : "muted"}>{d.deviceName}</b>
          <span className="muted">{fmtTime(d.lastSeen)}</span>
          {d.deviceId === myId && <span className="receipt-chip sent">{t("devices.current")}</span>}
          {!d.isActive && <span className="muted">{t("devices.offline")}</span>}
          <span style={{ flex: 1 }} />
          {confirmId === d.deviceId ? (
            <>
              <button
                className="mini"
                onClick={() => {
                  void s.deactivateDevice(d.deviceId);
                  setConfirmId(null);
                }}
              >
                {t("rules.confirmDelete")}
              </button>
              <button className="mini" onClick={() => setConfirmId(null)}>
                {t("rules.cancel")}
              </button>
            </>
          ) : (
            <button className="mini" disabled={!d.isActive} onClick={() => setConfirmId(d.deviceId)}>
              {t("devices.deactivate")}
            </button>
          )}
        </div>
      ))}
    </div>
  );
}

export function SettingsView() {
  const t = useT();
  const s = useStore();
  const info = s.info;
  // 2026-12-27：关于卡「Jmail + 版本号」行——版本取 tauri.conf 单一来源
  // （api.appVersion() → @tauri-apps/api/app getVersion()），不硬编码版本号。
  const [appVersion, setAppVersion] = React.useState("");
  React.useEffect(() => {
    void api
      .appVersion()
      .then((v) => setAppVersion(typeof v === "string" ? v.trim() : ""))
      .catch(() => void 0);
  }, []);
  const [tab, setTab] = React.useState<Tab>("general");
  // 开发阶段 相关改进①：重新授权对话框（账号 id + 新密码输入）与删除确认（软删）
  const [reauthId, setReauthId] = React.useState<number | null>(null);
  const [reauthPw, setReauthPw] = React.useState("");
  const [reauthErr, setReauthErr] = React.useState("");
  const [reauthBusy, setReauthBusy] = React.useState(false);
  const [deleteId, setDeleteId] = React.useState<number | null>(null);
  const doReauth = async () => {
    if (reauthId == null || reauthPw.length === 0) return;
    setReauthBusy(true);
    setReauthErr("");
    try {
      await api.updateAccountSecret(reauthId, reauthPw);
      setReauthId(null);
      setReauthPw("");
      s.showToast("settings.reauthOk");
    } catch (e) {
      setReauthErr(e instanceof Error ? e.message : String(e));
    } finally {
      setReauthBusy(false);
    }
  };
  const doDelete = async () => {
    if (deleteId == null) return;
    try {
      const r = await api.deleteAccount(deleteId, false);
      setDeleteId(null);
      s.showToast("settings.deleteOk");
      void r;
      await s.refreshAccounts();
      await s.loadThreads(true);
    } catch (e) {
      s.showError(e);
      setDeleteId(null);
    }
  };
  // 开发阶段 相关改进：在线升级状态
  const [latest, setLatest] = React.useState<LatestRelease | null>(null);
  // 相关改进⑧：三色状态（ok=已是最新·绿 / avail=新版本·橙 / fail=失败·红），
  // 渲染于「检查更新」按钮右侧行内（原灰色 muted 底部行移除；updText = 状态文案）。
  const [updState, setUpdState] = React.useState<"idle" | "ok" | "avail" | "fail">("idle");
  const [updText, setUpdText] = React.useState("");
  // 匿名使用统计开关（相关改进 · 0.8.22）：读 core stats 原语（关闭即清队列零外发）
  const [statsOn, setStatsOn] = React.useState(false);
  React.useEffect(() => {
    void api
      .statsEnabled()
      .then((v) => setStatsOn(v))
      .catch(() => void 0); // fail-silent：读失败保持默认关闭展示
  }, []);
  // 0.8.15：auto 开关 / 检查中 / 升级进度全部读共享 store（updateBanner.ts）——
  // 设置页不再持有第二套调度与第二套升级状态；横幅发起的升级在此页同样可见进度。
  const banner = useUpdateBanner();
  const autoUpdate = banner.autoUpdate;
  const checking = banner.checking;
  const upg = useUpgradeState();
  const upgView = upgradeProgressView(upg);
  // done 也视为进行中（壳侧 1.2s 后重启交接），与旧实现 ok 分支保持按钮禁用口径一致
  const upgrading = upg.status === "running" || upg.status === "done";

  const performUpdate = () => {
    if (upgrading || !latest) return;
    // 与横幅同一条共享升级动线（进度/终态事件落共享 store，两处同源显示）
    startUpgrade();
  };
  const [sig, setSig] = React.useState(() => localStorage.getItem("jmail.signature") ?? "");
  const tabs: Array<{ key: Tab; label: string }> = [
    { key: "general", label: t("settings.tabGeneral") },
    { key: "accounts", label: t("settings.tabAccounts") },
    { key: "rules", label: t("settings.tabRules") },
    { key: "compose", label: t("settings.tabCompose") },
    { key: "network", label: t("settings.tabNetwork") },
    { key: "security", label: t("settings.tabSecurity") },
    { key: "advanced", label: t("settings.tabAdvanced") },
  ];

  const toggle = (id: string) => {
    if (s.toolbar.includes(id)) {
      void s.applyToolbar(s.toolbar.filter((b) => b !== id));
    } else {
      void s.applyToolbar([...s.toolbar, id]);
    }
  };
  const shift = (id: string, delta: number) => {
    const i = s.toolbar.indexOf(id);
    if (i === -1) return;
    void s.applyToolbar(move(s.toolbar, i, i + delta));
  };

  const modeText =
    info?.dataMode === "fallback"
      ? t("status.fallback")
      : info?.dataMode === "explicit"
        ? `${t("settings.portableYes")}（--data-dir / JmailData）`
        : t("settings.portableYes");

  /** 开发阶段 相关改进：检查更新（壳侧 latest.json 拉取 + 版本比较；JMAIL_UPDATE_URL
   * 可覆盖测试清单）。忽略此版本持久记忆。
   * 相关改进⑪：状态机竞态修复——(a) checkingRef 互斥：手动点击/定时触发/
   * 重复入队不再并发（按钮不因并发触发反复翻转「正在检查更新…」）。
   * 0.8.15：改走共享检查入口（同一把互斥锁 + 同一状态源；成功才写 lastCheckAt、
   * 失败由执行器写日志）；删除本页第二套定时调度 effect，设置页只读共享状态。 */
    const checkingRef = React.useRef(false);
    const checkUpdate = async () => {
    if (checkingRef.current) return;
    checkingRef.current = true;
    setUpdState("idle");
    setUpdText("");
    try {
      const r = await checkForUpdateShared();
      const ignored = localStorage.getItem("jmail.updater.ignored") ?? "";
      // 开发阶段 设计决策：forced（低于 min_version 强更线）无视「忽略此版本」记忆——
      // 升级动线不可关闭（04 §6.2-2）；普通版本仍尊重用户忽略选择。
      if (r && r.version && (r.forced || r.version !== ignored)) {
        setLatest(r);
        setUpdState("avail");
        setUpdText(t("updater.banner", { v: r.version }));
      } else if (r && r.version === ignored) {
        setLatest(null);
        setUpdState("avail");
        setUpdText(t("updater.banner", { v: r.version }));
      } else {
        setLatest(null);
        setUpdState("ok");
        setUpdText(t("updater.newest"));
      }
    } catch (e) {
      setUpdState("fail");
      setUpdText(t("updater.unavailable"));
      void e;
    } finally {
      checkingRef.current = false;
    }
  };
  // 0.8.15：自动检查调度只在 App/updateBanner（startAutoUpdateCheck）一处；
  // 原设置页挂载期第二套 effect（3s 首查+周期复查）已删除，避免双调度与
  // 设置页独有一份检查结果。复查间隔仍取 store，auto 开关切换时传给共享运行时。
  const intervalH = s.updateCheckIntervalHours;

  // 相关改进⑯：复查时长**五个独立数字输入框并排**（时[仅 0/6/12]/天/周/
  // 月/年；默认 0/1/0/0/0；各框带单位后缀）——替换原「数值+单位下拉」形态
  // （项目负责人 明确不要下拉）。探测周期 = 非零项换算求和（store.setUpdateCheckIntervalUnits）。
  const unitsFromStore = s.updateCheckUnits;
  const [uHour, setUHour] = React.useState<string>(String(unitsFromStore.hour));
  const [uDay, setUDay] = React.useState<string>(String(unitsFromStore.day));
  const [uWeek, setUWeek] = React.useState<string>(String(unitsFromStore.week));
  const [uMonth, setUMonth] = React.useState<string>(String(unitsFromStore.month));
  const [uYear, setUYear] = React.useState<string>(String(unitsFromStore.year));
  const applyUnits = () => {
    void s.setUpdateCheckIntervalUnits({
      hour: Math.round(Number(uHour) || 0),
      day: Math.round(Number(uDay) || 0),
      week: Math.round(Number(uWeek) || 0),
      month: Math.round(Number(uMonth) || 0),
      year: Math.round(Number(uYear) || 0),
    });
  };
  /** 时框提交：相关改进⑪——非 0/6/12 弹提示告知只能输入 6 或 12（0 =
   * 不启用，静默归零）；合法值照常落盘。 */
  const clampHourInput = () => {
    const n = Math.round(Number(uHour) || 0);
    if (n === 6 || n === 12) {
      applyUnits();
      return;
    }
    if (n !== 0) s.showToast("updater.hourOnly");
    setUHour("0");
    void s.setUpdateCheckIntervalUnits({
      hour: 0,
      day: Math.round(Number(uDay) || 0),
      week: Math.round(Number(uWeek) || 0),
      month: Math.round(Number(uMonth) || 0),
      year: Math.round(Number(uYear) || 0),
    });
  };

  return (
    <div className="settings-page">
      <div className="settings-head">
        <h2>⚙ {t("settings.title")}</h2>
        <button className="primary" onClick={() => s.setView("mail")}>
          ← {t("settings.back")}
        </button>
      </div>
      {/* 分类 Tab（满宽行） */}
      <div className="settings-tabs" role="tablist">
        {tabs.map((x) => (
          <button
            key={x.key}
            role="tab"
            aria-selected={tab === x.key}
            className={tab === x.key ? "active" : ""}
            onClick={() => setTab(x.key)}
          >
            {x.label}
          </button>
        ))}
      </div>
      <div className="settings-body">
        {tab === "general" && (
          <>
            <div className="card">
              <h3>{t("settings.appearance")}</h3>
              <div className="rowline">
                <span className="label">{t("settings.theme")}</span>
                <button className={s.theme === "light" ? "primary" : ""} onClick={() => s.setTheme("light")}>
                  {t("settings.themeLight")}
                </button>
                <button className={s.theme === "dark" ? "primary" : ""} onClick={() => s.setTheme("dark")}>
                  {t("settings.themeDark")}
                </button>
              </div>
              <div className="rowline">
                <span className="label">{t("settings.language")}</span>
                {(["zh", "zh-TW", "en"] as Lang[]).map((l) => (
                  <button key={l} className={s.lang === l ? "primary" : ""} onClick={() => s.setLang(l)}>
                    {l === "zh" ? "简体中文" : l === "zh-TW" ? "繁體中文" : "English"}
                  </button>
                ))}
              </div>
              <div className="rowline">
                <span className="label">{t("settings.layout")}</span>
                {(
                  [
                    ["bottom", "settings.layoutBottom"],
                    ["right", "settings.layoutRight"],
                    ["list", "settings.layoutList"],
                  ] as const
                ).map(([mode, key]) => (
                  <button
                    key={mode}
                    className={s.readerLayout === mode ? "primary" : ""}
                    onClick={() => {
                      useStore.setState({ readerLayout: mode, readerCollapsed: false });
                      void s.saveUiPatch({ readerLayout: mode, readerCollapsed: false });
                    }}
                  >
                    {t(key)}
                  </button>
                ))}
              </div>
              <div className="muted" style={{ marginTop: 4 }}>
                {t("settings.layoutHint")}
              </div>
            </div>
            {/* 2026-12-17 项目负责人：关闭窗口时行为三态（与关闭对话框记忆共用 store.closeBehavior） */}
            <div className="card">
              <h3>{t("settings.closeBehavior")}</h3>
              <div className="rowline">
                <span className="label">{t("settings.closeBehaviorLabel")}</span>
                {(
                  [
                    ["ask", "settings.closeBehaviorAsk"],
                    ["tray", "settings.closeBehaviorTray"],
                    ["quit", "settings.closeBehaviorQuit"],
                  ] as const
                ).map(([mode, key]) => (
                  <button
                    key={mode}
                    className={s.closeBehavior === mode ? "primary" : ""}
                    onClick={() => void s.setCloseBehavior(mode)}
                  >
                    {t(key)}
                  </button>
                ))}
              </div>
              <div className="muted" style={{ marginTop: 4 }}>
                {t("settings.closeBehaviorHint")}
              </div>
            </div>
            {/* 开发阶段 相关改进：自定义主题色（预设 6 色 + picker；即时生效 + 持久化） */}
            <CustomColorCard />
            {/* 开发阶段 相关改进：智能通知（新邮件系统通知开关，默认开） */}
            <NotifyCard />
            {/* 开发阶段 相关改进：在线升级三件套
                相关改进⑪：三块分隔排列（检查更新 / 启动自动检查 / 复查间隔
                各占一行）；「（每 1 小时复查）」与「当前每 {h} 小时复查一次」提示
                均去除；小时输入非 6/12 弹提示。 */}
            <div className="card">
              <h3>{t("updater.title")}</h3>
              <div className="rowline">
                <span className="label">{t("updater.current")}</span>
                <span className="kv">{info?.apiVersion ?? "—"}</span>
              </div>
              {latest && (
                <div className="rowline">
                  <span className="label">{t("updater.latest")}</span>
                  <span className="kv" style={{ color: "var(--c-primary)", fontWeight: 600 }}>
                    v{latest.version}
                  </span>
                </div>
              )}
              {latest && latest.notes && (
                <div className="rowline">
                  <span className="label">{t("updater.log")}</span>
                  <span className="kv" style={{ whiteSpace: "pre-wrap" }}>
                    {latest.notes}
                  </span>
                </div>
              )}
              {/* ⑪块1：检查更新按钮（相关改进⑧：右侧三色行内状态——
                  绿=已是最新版本 / 橙=新版本 vX 可用 / 红=检查失败） */}
              <div className="rowline">
                <span className="label">{t("updater.check")}</span>
                <button className="primary" disabled={checking} onClick={() => void checkUpdate()}>
                  {checking ? t("updater.checking") : t("updater.check")}
                </button>
                {!checking && updState === "ok" && (
                  <span className="upd-status upd-ok">✓ {updText}</span>
                )}
                {!checking && updState === "avail" && (
                  <span className="upd-status upd-avail">↑ {updText}</span>
                )}
                {!checking && updState === "fail" && (
                  <span className="upd-status upd-fail">✕ {updText}</span>
                )}
              </div>
              {/* ⑪块2：启动自动检查更新勾选（独立行；相关改进⑨：真 switch 统一开关形态） */}
              <div className="rowline">
                <span className="label">{t("updater.autoLabel")}</span>
                <button
                  className={`switch ${autoUpdate ? "on" : ""}`}
                  role="switch"
                  aria-checked={autoUpdate}
                  aria-label={t("updater.autoLabel")}
                  onClick={() => {
                    const v = !autoUpdate;
                    // 0.8.15：共享开关——落盘 + 立即启停自动检查调度（运行时生效）
                    setAutoUpdateEnabled(v, intervalH);
                  }}
                >
                  <span className="knob" />
                </button>
              </div>
              {/* 匿名使用统计开关（相关改进 · 0.8.22）：switch 统一形态（相关改进⑨）；
                  关闭 = core 清空离线队列且零外发（口径同 Android/Harmony 设置页） */}
              <div className="rowline">
                <span className="label">{t("settings.stats")}</span>
                <button
                  className={`switch ${statsOn ? "on" : ""}`}
                  role="switch"
                  aria-checked={statsOn}
                  aria-label={t("settings.stats")}
                  onClick={() => {
                    const v = !statsOn;
                    setStatsOn(v);
                    void api.statsSetEnabled(v).catch(() => setStatsOn(!v)); // 失败回滚展示
                  }}
                >
                  <span className="knob" />
                </button>
                <span className="muted">{t("settings.statsDesc")}</span>
              </div>
              {/* ⑪块3：复查时长五个独立数字输入框并排（时[仅 0/6/12]/天/周/月/年，
                  各框带单位后缀；时非 6/12 弹提示；默认 0/1/0/0/0；非零项换算求和） */}
              {autoUpdate && (
                <div className="rowline">
                  <span className="label">{t("updater.intervalLabel")}</span>
                  {(
                    [
                      ["hour", uHour, setUHour, clampHourInput, t("updater.unitHour"), 72],
                      ["day", uDay, setUDay, applyUnits, t("updater.unitDay"), 64],
                      ["week", uWeek, setUWeek, applyUnits, t("updater.unitWeek"), 64],
                      ["month", uMonth, setUMonth, applyUnits, t("updater.unitMonth"), 64],
                      ["year", uYear, setUYear, applyUnits, t("updater.unitYear"), 64],
                    ] as const
                  ).map(([key, val, setVal, onCommit, unitLabel, w]) => (
                    <span
                      key={key}
                      style={{ display: "inline-flex", alignItems: "center", gap: 4 }}
                    >
                      <input
                        type="number"
                        min={0}
                        max={key === "hour" ? 12 : undefined}
                        step={1}
                        style={{ width: w }}
                        value={val}
                        onChange={(e) => setVal(e.target.value)}
                        onBlur={onCommit}
                      />
                      <span className="muted" style={{ fontSize: "var(--fs-sm)" }}>
                        {unitLabel}
                      </span>
                    </span>
                  ))}
                </div>
              )}
              {/* 开发阶段 设计决策：升级动线（perform_update）——立即升级走壳侧
                  验签→下载→校验→rename-swap→重启；验签/校验失败回退跳浏览器
                  手动下载（openExternal），「稍后/忽略」保留；forced（低于
                  min_version 强更线）时稍后/忽略隐藏——升级动线不可关闭。 */}
              {latest && (
                <div className="rowline">
                  <span className="label" />
                  <button
                    className="primary"
                    disabled={upgrading}
                    onClick={() => void performUpdate()}
                  >
                    {upgrading ? t("updater.performing") : t("updater.upgradeNow", { v: latest.version })}
                  </button>
                  {!latest.forced && (
                    <>
                      <button disabled={upgrading} onClick={() => setLatest(null)}>
                        {t("updater.later")}
                      </button>
                      <button
                        className="ghost"
                        disabled={upgrading}
                        onClick={() => {
                          localStorage.setItem("jmail.updater.ignored", latest.version);
                          setLatest(null);
                        }}
                      >
                        {t("updater.ignore")}
                      </button>
                    </>
                  )}
                </div>
              )}
              {latest && latest.forced && (
                <div className="rowline">
                  <span className="label" />
                  <span className="muted" style={{ color: "var(--c-warning)" }}>
                    {t("updater.forcedNote", { min: latest.minVersion })}
                  </span>
                </div>
              )}
              {/* 开发阶段 设计决策：升级进度条（download 段百分比；其余阶段不定态文案） */}
              {/* 0.8.15：进度条读共享 useUpgradeState（横幅/设置页任一入口发起升级，
                  本页都渲染同一进度；不再只看本页本地 upgrading） */}
              {upgView.showBar && (
                <div className="rowline">
                  <span className="label">{t("updater.progressLabel")}</span>
                  <span style={{ flex: 1, display: "flex", alignItems: "center", gap: 8 }}>
                    <span
                      style={{
                        flex: 1,
                        height: 6,
                        borderRadius: 9999,
                        background: "var(--c-surface-alt)",
                        overflow: "hidden",
                        display: "block",
                      }}
                    >
                      <span
                        style={{
                          display: "block",
                          height: "100%",
                          width: `${upgView.widthPercent}%`,
                          background: "var(--c-primary)",
                          transition: "width 240ms ease",
                        }}
                      />
                    </span>
                    <span className="muted" style={{ fontSize: "var(--fs-sm)", minWidth: 44 }}>
                      {upgView.percent !== null ? `${Math.round(upgView.percent)}%` : "…"}
                    </span>
                  </span>
                </div>
              )}
              {upgView.showStatus && (
                <div className="rowline">
                  <span className="label">{t("updater.statusLabel")}</span>
                  <span className="kv" style={{ whiteSpace: "pre-wrap" }}>
                    {upg.message}
                  </span>
                </div>
              )}
              {/* 开发阶段 设计决策：失败态（红）+ 验签失败/校验失败 → 跳浏览器手动下载回退 */}
              {upgView.failed && (
                <div className="rowline">
                  <span className="label" />
                  <span className="upd-status upd-fail" style={{ flex: 1 }}>
                    ✕ {upg.message}
                  </span>
                  {upgView.manualFallback && (
                    <button
                      className="primary"
                      onClick={() =>
                        void api.openExternal(latest?.url ?? "https://jmail.cn/download.html")
                      }
                    >
                      {t("updater.manualDl")}
                    </button>
                  )}
                </div>
              )}
              {/* 相关改进⑧：检查结果状态已入按钮右侧行内三色（原 muted 底部行移除） */}
            </div>
            {/* 工具栏自定义（常用类迁移；既有能力） */}
            <div className="card">
              <h3>{t("settings.toolbar")}</h3>
              <div className="muted" style={{ marginBottom: 8 }}>
                {t("settings.toolbarHint")}
              </div>
              {TOOLBAR_POOL.map((id) => {
                const idx = s.toolbar.indexOf(id);
                const visible = idx !== -1;
                return (
                  <div className="tbrow tbrow-sep" key={id}>
                    <span className="order">{visible ? idx + 1 : "—"}</span>
                    {/* 开发阶段 P1-④：显隐开关（相关改进⑨：checkbox → 真 switch 统一形态）
                        + 去英文 key chip——每项 = switch + 中文标签 + ↑↓ 排序 */}
                    <label style={{ flex: 1, display: "flex", alignItems: "center", gap: 8 }}>
                      <button
                        className={`switch ${visible ? "on" : ""}`}
                        role="switch"
                        aria-checked={visible}
                        aria-label={t(TOOLBAR_LABEL[id])}
                        onClick={() => toggle(id)}
                      >
                        <span className="knob" />
                      </button>
                      <span>{t(TOOLBAR_LABEL[id])}</span>
                    </label>
                    {visible && (
                      <>
                        <button className="mini" title={t("toolbar.up")} onClick={() => shift(id, -1)} disabled={idx === 0}>
                          ↑
                        </button>
                        <button
                          className="mini"
                          title={t("toolbar.down")}
                          onClick={() => shift(id, 1)}
                          disabled={idx === s.toolbar.length - 1}
                        >
                          ↓
                        </button>
                      </>
                    )}
                  </div>
                );
              })}
              <div style={{ marginTop: 8 }}>
                <button onClick={() => void s.resetToolbar()}>{t("settings.toolbarReset")}</button>
              </div>
            </div>
            {/* 开发阶段 相关改进：关于/数据卡仅在常用 Tab 渲染（其余 Tab 移除重复） */}
            <div className="card">
              <h3>{t("settings.about")}</h3>
              <div className="rowline">
                <span className="label">{t("updater.current")}</span>
                <span className="kv">{appVersion ? `Jmail v${appVersion}` : "Jmail"}</span>
              </div>
              <div className="rowline">
                <span className="label">{t("settings.keystore")}</span>
                <span className="kv">{info?.keystoreKind ?? "—"}</span>
              </div>
              <div className="rowline">
                <span className="label">{t("settings.dataDir")}</span>
                <span className="kv">
                  {info?.dataDir ?? "—"}
                  {info ? ` · ${modeText}` : ""}
                </span>
              </div>
              {info?.migratedFrom && (
                <div className="rowline">
                  <span className="label" />
                  <span className="kv">
                    {t("status.migrated")} ← {info.migratedFrom}
                  </span>
                </div>
              )}
              <div className="rowline">
                <span className="label" />
                <span className="muted">{t("about.privacy")}</span>
              </div>
            </div>
          </>
        )}

        {tab === "accounts" && (
          <div className="card">
            <h3>{t("settings.accounts")}</h3>
            {s.accounts.map((a) => (
              <div className="acct acct-sep" key={a.id}>
                <span className="dot" style={{ background: a.color || "var(--c-primary)", width: 10, height: 10, borderRadius: 99 }} />
                <b>{a.displayName || a.email}</b>
                <span className="muted">{a.email}</span>
                <span className="chip">{a.provider}</span>
                <span style={{ flex: 1 }} />
                {/* 开发阶段 相关改进：摘要显示开关（按账号区隔；默认关=不显示列表摘要）
                    相关改进⑨：checkbox → 真 switch（开关形态统一） */}
                <span style={{ display: "inline-flex", alignItems: "center", gap: 6, fontSize: "var(--fs-sm)" }}>
                  <button
                    className={`switch ${s.summaryOn[a.id] === true ? "on" : ""}`}
                    role="switch"
                    aria-checked={s.summaryOn[a.id] === true}
                    aria-label={t("settings.summaryOn")}
                    onClick={() => void s.setSummaryOn(a.id, s.summaryOn[a.id] !== true)}
                  >
                    <span className="knob" />
                  </button>
                  {t("settings.summaryOn")}
                </span>
                <button onClick={() => void s.syncAccount(a.id)} disabled={s.syncActive}>
                  ⇄ {t("settings.accountSync")}
                </button>
                <button
                  onClick={() => {
                    setReauthId(a.id);
                    setReauthPw("");
                    setReauthErr("");
                  }}
                  title={t("settings.reauthHint")}
                >
                  🔑 {t("settings.accountReauth")}
                </button>
                <button onClick={() => setDeleteId(a.id)} title={t("settings.deleteHint")}>
                  🗑 {t("settings.accountDelete")}
                </button>
              </div>
            ))}
            {s.accounts.length === 0 && <div className="muted">{t("list.emptyHint")}</div>}
            {/* 开发阶段 相关改进①：重新授权对话框（密码重验证；test_connection 分探 → KeyStore 覆盖） */}
            {reauthId != null && (
              <div className="dlg-overlay" role="dialog" aria-modal="true">
                <div className="dlg" style={{ minWidth: 360 }}>
                  <h3>{t("settings.reauthTitle")}</h3>
                  <div className="rowline">
                    <span className="label">{t("settings.reauthPassword")}</span>
                    <input
                      type="password"
                      style={{ flex: 1 }}
                      value={reauthPw}
                      autoFocus
                      onChange={(e) => setReauthPw(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void doReauth();
                      }}
                    />
                  </div>
                  {reauthErr && (
                    <div className="muted" style={{ color: "var(--c-danger, #ef5350)", marginTop: 6 }}>
                      {reauthErr}
                    </div>
                  )}
                  <div className="dlg-actions">
                    <button className="primary" disabled={reauthBusy || reauthPw.length === 0} onClick={() => void doReauth()}>
                      {reauthBusy ? t("settings.reauthTesting") : t("settings.reauthOkBtn")}
                    </button>
                    <button className="ghost cancel-btn" onClick={() => setReauthId(null)}>
                      {t("common.cancel")}
                    </button>
                  </div>
                </div>
              </div>
            )}
            {/* 开发阶段 相关改进①：删除账号确认（软删 purge=false 可恢复） */}
            {deleteId != null && (
              <ConfirmDialog
                title={t("settings.deleteTitle")}
                body={t("settings.deleteBody")}
                confirmKey="common.delete"
                onConfirm={() => {
                  void doDelete();
                  return Promise.resolve();
                }}
                onCancel={() => setDeleteId(null)}
              />
            )}
            {/* 相关改进⑮：「删除/重新授权将于后续版本开放（开发阶段+）」占位
                提示行已删除（删除/重新授权功能 开发阶段 相关改进① 已实装，提示过时） */}
          </div>
        )}

        {tab === "rules" && <RulesView />}

        {/* 开发阶段：安全 Tab = Hello 解锁 + OpenPGP 管理 + 设备绑定 三卡 */}
        {tab === "security" && (
          <>
            <SecurityCard />
            <PgpCard />
            <DevicesCard />
          </>
        )}

        {tab === "compose" && (
          <div className="card">
            <h3>{t("settings.tabCompose")}</h3>
            <div className="rowline">
              <span className="label">{t("compose.signature")}</span>
              <textarea
                value={sig}
                onChange={(e) => setSig(e.target.value)}
                onBlur={() => localStorage.setItem("jmail.signature", sig)}
                rows={4}
                style={{ flex: 1, fontFamily: "inherit", fontSize: "var(--fs-sm)" }}
                placeholder={t("compose.signatureHint")}
              />
            </div>
            <div className="muted" style={{ marginTop: 4 }}>
              {t("compose.signatureNote")}
            </div>
            <div className="rowline">
              <span className="label">{t("compose.replyHeaderStyle")}</span>
              <button className="primary">
                {t("compose.replyHeaderAuto")}
              </button>
            </div>
          </div>
        )}

        {tab === "network" && <ProxyCard />}

        {tab === "advanced" && (
          <>
            {/* 2026-12-12: VIP 激活（离线 Ed25519 验签，不依赖服务端） */}
            <VipCard />
            <div className="card">
              <h3>{t("settings.tabAdvanced")}</h3>
              <div className="rowline">
                <span className="label">{t("advanced.plainTextRead")}</span>
                {/* 开发阶段 B3：统一开关形态（button.switch + knob，相关改进⑫ 同款）——
                    ON = 阅读窗恒纯文本视图（htmlOffer/HTML 视图隐藏）；ui-config 记忆 */}
                <button
                  className={`switch ${s.plainTextRead ? "on" : ""}`}
                  role="switch"
                  aria-checked={s.plainTextRead}
                  aria-label={t("advanced.plainTextRead")}
                  title={t("advanced.plainTextReadTip")}
                  onClick={() => void s.setPlainTextRead(!s.plainTextRead)}
                >
                  <span className="knob" />
                </button>
                <span className="kv" style={{ fontSize: "var(--fs-xs)" }}>
                  {s.plainTextRead ? t("advanced.on") : t("advanced.off")}
                </span>
              </div>
              <div className="rowline">
                <span className="label">{t("advanced.markReadOnView")}</span>
                {/* 相关改进⑫：假开关（纯字符「开」）改真 toggle 控件——
                    store markReadOnOpen 真状态；OFF = 打开邮件不再自动置已读 */}
                <button
                  className={`switch ${s.markReadOnOpen ? "on" : ""}`}
                  role="switch"
                  aria-checked={s.markReadOnOpen}
                  aria-label={t("advanced.markReadOnView")}
                  onClick={() => void s.setMarkReadOnOpen(!s.markReadOnOpen)}
                >
                  <span className="knob" />
                </button>
                <span className="kv" style={{ fontSize: "var(--fs-xs)" }}>
                  {s.markReadOnOpen ? t("advanced.on") : t("advanced.off")}
                </span>
              </div>
              <div className="rowline">
                {/* 相关改进「会话聚合开关」：ON=同主题同人邮件归并会话行（现行为）；
                    OFF（默认）= 每封邮件独立一行。区分于账户层「邮件聚合显示」。 */}
                <span className="label">{t("advanced.threadGroup")}</span>
                <button
                  className={`switch ${s.threadGroupOn ? "on" : ""}`}
                  role="switch"
                  aria-checked={s.threadGroupOn}
                  aria-label={t("advanced.threadGroup")}
                  title={t("advanced.threadGroupTip")}
                  onClick={() => void s.setThreadGroupOn(!s.threadGroupOn)}
                >
                  <span className="knob" />
                </button>
                <span className="kv" style={{ fontSize: "var(--fs-xs)" }}>
                  {s.threadGroupOn ? t("advanced.on") : t("advanced.off")}
                </span>
              </div>
              <div className="muted" style={{ marginTop: 4 }}>
                {t("advanced.shortcutNote")}
              </div>
            </div>
            <MasterPasswordCard />
          </>
        )}

      </div>
    </div>
  );
}


/** 2026-12-13：VIP 入口卡 —— 父级边界收口版。
 *
 * 2026-12-13 评审 裁定：父级只带「能力探测 + 跳转」。
 * 2026-12-14 项目负责人 例外通道授权直接改：本卡内恢复**激活码输入认证**——
 * 入口=直接在卡片输入激活码，不再要求走账户向导。实现只复用壳侧既有
 * command（`api.activatePro` / `api.deactivatePro` → commands.rs activate_pro_cmd /
 * deactivate_pro_cmd → core FFI 离线 Ed25519 验签），**不重复实现验签**。
 * 状态展示读同一 core verify 真值（proStatus）：未激活 / 已激活·到期 / 已过期·降级。
 */
const VIP_UPGRADE_URL_DEFAULT = "https://jmail.vip/";

function VipCard() {
  const t = useT();
  const s = useStore();
  const [status, setStatus] = React.useState<{ valid: boolean; message: string; expired: boolean; payload?: { email: string; expires_at: number | null } | null } | null>(null);
  const [url, setUrl] = React.useState(VIP_UPGRADE_URL_DEFAULT);
  const [entryOn, setEntryOn] = React.useState(true);
  const [code, setCode] = React.useState("");
  const [busy, setBusy] = React.useState<null | "activate" | "deactivate">(null);
  const [actMsg, setActMsg] = React.useState<{ ok: boolean; text: string } | null>(null);

  const refresh = React.useCallback(async () => {
    try {
      const r = await api.proStatus();
      setStatus({ valid: r.valid, message: r.message, expired: r.expired, payload: r.payload ? { email: r.payload.email, expires_at: r.payload.expires_at } : null });
    } catch (e) {
      setStatus({ valid: false, message: String(e), expired: false });
    }
  }, []);

  /** 2026-12-14 卡内激活：验签+落库都在壳侧 activate_pro_cmd（core FFI）一步完成 */
  const activate = React.useCallback(async () => {
    const trimmed = code.trim();
    if (!trimmed) return;
    setBusy("activate");
    setActMsg(null);
    try {
      const r = await api.activatePro(trimmed);
      setActMsg({ ok: r.valid, text: r.valid ? t("vip.stateActive") : r.message });
      setCode("");
      await refresh();
      await s.refreshVipState();
    } catch (e) {
      setActMsg({ ok: false, text: String(e) });
    } finally {
      setBusy(null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [code, refresh]);

  /** 2026-12-14 卡内解除：壳侧 deactivate_pro_cmd 清 keystore */
  const deactivate = React.useCallback(async () => {
    setBusy("deactivate");
    setActMsg(null);
    try {
      await api.deactivatePro();
      setActMsg({ ok: true, text: t("vip.stateInactive") });
      await refresh();
      await s.refreshVipState();
    } catch (e) {
      setActMsg({ ok: false, text: String(e) });
    } finally {
      setBusy(null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refresh]);

  React.useEffect(() => {
    void refresh();
  }, [refresh]);

  // ui-config 读：vipUrl / vipEntryOn（缺省 = 默认链接 + 入口开）
  React.useEffect(() => {
    void (async () => {
      try {
        const raw = await api.uiConfigGet();
        const cfg = raw ? (JSON.parse(raw) as Record<string, unknown>) : {};
        if (typeof cfg.vipUrl === "string" && cfg.vipUrl.trim()) setUrl(cfg.vipUrl);
        if (typeof cfg.vipEntryOn === "boolean") setEntryOn(cfg.vipEntryOn);
      } catch {
        // 读失败用默认值，不打断设置页
      }
    })();
  }, []);

  /** ui-config 局部补丁（读-改-写，保留其他字段；失败静默，不阻断交互） */
  const patch = React.useCallback(async (kv: Record<string, unknown>) => {
    try {
      const raw = await api.uiConfigGet();
      const cfg = raw ? (JSON.parse(raw) as Record<string, unknown>) : {};
      await api.uiConfigSet(JSON.stringify({ ...cfg, ...kv }));
    } catch {
      // 记忆失败不回滚 UI：下次启动回落默认值即可
    }
  }, []);

  // 到期感知：窗口重新获得焦点时重读一次（权威判定仍在 core 的 verify 结果）
  React.useEffect(() => {
    const onFocus = () => {
      void refresh();
      void s.refreshVipState();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const isRevoked = !!status && !status.valid && status.message.startsWith("REVOKED:");
  return (
    <div className="card">
      <h3>{t("vip.title")}</h3>
      <div className="rowline">
        <span className="label">{t("vip.licenseState")}</span>
        <span style={{ color: isRevoked ? "var(--c-danger)" : status?.valid && !status?.expired ? "var(--c-success)" : "var(--c-text-secondary)" }}>
          {status
            ? status.valid && !status.expired
              ? t("vip.stateActive")
              : isRevoked
                ? t("vip.stateRevoked")
                : status.expired
                  ? t("vip.stateExpired")
                  : t("vip.stateInactive")
            : t("vip.stateReading")}
        </span>
      </div>
      {/* S11 §11.5⑤：吊销态明细（core 已 sanitize 截断；与「验签失败/过期」文案可机读区分） */}
      {isRevoked && (
        <div className="muted" style={{ marginTop: 4, color: "var(--c-danger)" }}>
          {status?.message.startsWith("REVOKED:") ? status.message.slice("REVOKED:".length).trim() : status?.message}
        </div>
      )}
      {status?.valid && !status.expired && status.payload?.expires_at && (
        <div className="rowline">
          <span className="label">{t("vip.expiresAt")}</span>
          <span>{new Date(status.payload.expires_at * 1000).toLocaleDateString()}</span>
        </div>
      )}
      {/* 2026-12-14：卡内激活码认证（复用壳侧 command，离线验签在 core） */}
      {!status?.valid || status.expired ? (
        <div className="rowline" style={{ marginTop: 8 }}>
          <span className="label">{t("vip.codeLabel")}</span>
          <input
            type="password"
            value={code}
            onChange={(e) => setCode(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !busy) void activate();
            }}
            placeholder={t("vip.codePlaceholder")}
            autoComplete="off"
            style={{ flex: 1, minWidth: 240, fontSize: "var(--fs-sm)" }}
          />
          <button className="primary" onClick={() => void activate()} disabled={busy !== null || !code.trim()}>
            {busy === "activate" ? t("vip.activating") : t("vip.activate")}
          </button>
        </div>
      ) : (
        <div className="rowline" style={{ marginTop: 8 }}>
          <span className="label">{t("vip.licenseState")}</span>
          <button onClick={() => void deactivate()} disabled={busy !== null}>
            {busy === "deactivate" ? t("vip.deactivating") : t("vip.deactivate")}
          </button>
        </div>
      )}
      {actMsg && (
        <div className="muted" style={{ color: actMsg.ok ? "var(--c-success)" : "var(--c-danger)", marginTop: 4 }}>
          {actMsg.text}
        </div>
      )}
      <div className="rowline">
        <span className="label">升级入口</span>
        <button
          className={`switch ${entryOn ? "on" : ""}`}
          role="switch"
          aria-checked={entryOn}
          aria-label="升级入口"
          onClick={() => {
            const next = !entryOn;
            setEntryOn(next);
            void patch({ vipEntryOn: next });
          }}
        >
          <span className="knob" />
        </button>
        <span className="kv" style={{ fontSize: "var(--fs-xs)" }}>{entryOn ? "显示" : "隐藏"}</span>
      </div>
      {entryOn && (
        <>
          <div className="rowline">
            <span className="label">入口链接</span>
            <input
              type="text"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              onBlur={() => void patch({ vipUrl: url.trim() || VIP_UPGRADE_URL_DEFAULT })}
              placeholder={VIP_UPGRADE_URL_DEFAULT}
              style={{ flex: 1, minWidth: 240, fontSize: "var(--fs-sm)" }}
            />
            <button
              className="primary"
              onClick={() => void api.openExternal(url.trim() || VIP_UPGRADE_URL_DEFAULT).catch(() => {})}
            >
              了解 / 升级 VIP
            </button>
          </div>
          <div className="muted" style={{ marginTop: 4 }}>
            {t("vip.desc")}
          </div>
        </>
      )}
    </div>
  );
}
