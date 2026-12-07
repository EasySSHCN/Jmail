// W15 R-W4#2：便携主密码解锁窗（独立入口）——LOGO + 主密码输入 + 记得我 +
// 错误提示。解锁成功由壳侧关窗建主窗；本页零导航（Esc 无操作）。
// 视觉 = splash 同族（品牌红 accent + 深浅色随系统；色值内联同 splash 口径）。
// W25 R-052：Windows Hello 解锁按钮——偏好读 ui-config（helloUnlock，设置→安全
// 落盘）+ WebAuthn 平台认证器探测。
// W26 接线（R-052 P3⑧）：hello_unlock 壳命令已交付（WinRT UserConsentVerifier），
// 按钮全链生效；验证通过由壳侧关窗建主窗，便携主密码模式首解仍需主密码（提示内联）。
import React from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import logoLightUrl from "../src/assets/logo-plate-light.png";
import logoDarkUrl from "../src/assets/logo-plate-dark.png";

type WebAuthnProbe = {
  PublicKeyCredential?: {
    isUserVerifyingPlatformAuthenticatorAvailable?: () => Promise<boolean>;
  };
};

function App() {
  const dark = React.useMemo(
    () => window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false,
    [],
  );
  const [pw, setPw] = React.useState("");
  const [remember, setRemember] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const [err, setErr] = React.useState("");
  // W25 R-052：Hello 预留（偏好 + 可用性 + 独立忙态/错误行）
  const [helloOn, setHelloOn] = React.useState(false);
  const [helloAvail, setHelloAvail] = React.useState(false);
  const [helloBusy, setHelloBusy] = React.useState(false);
  const [helloErr, setHelloErr] = React.useState("");
  const inputRef = React.useRef<HTMLInputElement>(null);
  React.useEffect(() => {
    inputRef.current?.focus();
    // 偏好读取（解锁前 ui_config_get 可用；失败静默 = 默认关）
    void (async () => {
      try {
        const raw = await invoke<string>("ui_config_get");
        if (raw && raw !== "null") {
          const cfg = JSON.parse(raw) as Record<string, unknown>;
          setHelloOn(cfg.helloUnlock === true);
        }
      } catch {
        /* 默认关 */
      }
    })();
    const pk = (window as unknown as WebAuthnProbe).PublicKeyCredential;
    pk?.isUserVerifyingPlatformAuthenticatorAvailable?.()
      .then(setHelloAvail)
      .catch(() => setHelloAvail(false));
  }, []);
  const accent = dark ? "#EF5350" : "#C62828";
  const bg = dark ? "#1b1f27" : "#f7f8fa";
  const fg = dark ? "#e5e7eb" : "#1f2937";
  const sub = dark ? "#9aa1ad" : "#5f6672";
  const border = dark ? "#39404d" : "#d9dce3";

  const unlock = async () => {
    if (busy || !pw) return;
    setBusy(true);
    setErr("");
    try {
      await invoke("unlock_app", { password: pw, remember });
      // 成功：壳侧关闭本窗 + 建主窗；此处无需跳转
    } catch (e) {
      setErr(String(e).replace(/^解锁失败[:：]?\s*/i, "").slice(0, 120));
      setBusy(false);
      setPw("");
      inputRef.current?.focus();
    }
  };

  /** W26 接线（R-052 P3⑧）：Hello 解锁——壳侧 hello_unlock 已交付（WinRT
   * UserConsentVerifier 认证中心）：验证通过 → 壳侧完成解锁链（关窗建主窗）。
   * 便携主密码模式下首次解锁仍需主密码（数据密钥不由生物特征替代）→ 命令
   * 返回明确提示，此处原样展示。 */
  const helloUnlock = async () => {
    if (helloBusy) return;
    setHelloBusy(true);
    setHelloErr("");
    try {
      await invoke("hello_unlock");
      // 成功：壳侧关窗建主窗（同主密码路径）；本页无跳转
    } catch (e) {
      setHelloErr(String(e).replace(/^Hello[:：]?\s*/i, "").slice(0, 120));
      setHelloBusy(false);
    }
  };

  return (
    <div
      style={{
        height: "100vh",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        gap: 12,
        fontFamily: "'Segoe UI','Microsoft YaHei',sans-serif",
        background: bg,
        color: fg,
        userSelect: "none",
        padding: 16,
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <img src={dark ? logoDarkUrl : logoLightUrl} width={40} height={40} alt="Jmail" />
        <div style={{ fontSize: 16, fontWeight: 700 }}>
          <span style={{ color: accent }}>J</span>mail
          <span style={{ fontSize: 12, fontWeight: 400, marginLeft: 6, color: sub }}>捷妹儿</span>
        </div>
      </div>
      <div style={{ fontSize: 12, color: sub }}>输入便携主密码解锁数据</div>
      <input
        ref={inputRef}
        type="password"
        value={pw}
        onChange={(e) => setPw(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") void unlock();
        }}
        placeholder="主密码"
        disabled={busy}
        style={{
          width: 260,
          padding: "7px 10px",
          fontSize: 14,
          borderRadius: 6,
          border: `1px solid ${border}`,
          outline: "none",
          color: fg,
          background: dark ? "#232833" : "#fff",
        }}
      />
      <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: sub, cursor: "pointer" }}>
        <input
          type="checkbox"
          checked={remember}
          onChange={(e) => setRemember(e.target.checked)}
        />
        记得我（本次运行内免再输入）
      </label>
      <button
        onClick={() => void unlock()}
        disabled={busy || !pw}
        style={{
          width: 260,
          padding: "8px 0",
          fontSize: 14,
          fontWeight: 600,
          borderRadius: 6,
          border: "none",
          background: accent,
          color: "#fff",
          cursor: busy || !pw ? "default" : "pointer",
          opacity: busy || !pw ? 0.6 : 1,
        }}
      >
        {busy ? "解锁中…" : "解锁"}
      </button>
      <div style={{ minHeight: 16, fontSize: 12, color: accent }}>{err}</div>
      {/* W25 R-052：Windows Hello 解锁按钮（偏好开 + 平台认证器可用才显示） */}
      {helloOn && helloAvail && (
        <>
          <button
            onClick={() => void helloUnlock()}
            disabled={helloBusy}
            style={{
              width: 260,
              padding: "7px 0",
              fontSize: 13,
              borderRadius: 6,
              border: `1px solid ${accent}`,
              background: "transparent",
              color: accent,
              cursor: helloBusy ? "default" : "pointer",
              opacity: helloBusy ? 0.6 : 1,
            }}
          >
            {helloBusy ? "Hello 验证中…" : "🔑 使用 Windows Hello 解锁"}
          </button>
          <div style={{ minHeight: 16, fontSize: 12, color: accent }}>{helloErr}</div>
        </>
      )}
    </div>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
