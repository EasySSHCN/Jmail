// 账户添加向导（01 §2.1：QQ/163/126 授权码向导为国内主力；手动 IMAP/SMTP 表单 + 测试连接）。
// 流程：预设/自定义 → 表单 → 测试连接（壳侧桥接用例，20s 超时）→ add_account（凭据 DPAPI 落库）→ 首同步。
import React from "react";
import { useT } from "../i18n";
import { api, onSyncEvent } from "../api/client";
import type { AuthTypeStr, Security } from "../api/types";
import { accountColorPalette } from "../tokens";
import { wizardProgress } from "../wizardProgress";
import { useStore } from "../store";

interface Preset {
  key: "qq" | "163" | "126" | "custom";
  label: string;
  imapHost: string;
  imapPort: number;
  smtpHost: string;
  smtpPort: number;
  security: Security;
}

const PRESETS: Preset[] = [
  { key: "qq", label: "QQ 邮箱", imapHost: "imap.qq.com", imapPort: 993, smtpHost: "smtp.qq.com", smtpPort: 465, security: "tls" },
  { key: "163", label: "163 邮箱", imapHost: "imap.163.com", imapPort: 993, smtpHost: "smtp.163.com", smtpPort: 465, security: "tls" },
  { key: "126", label: "126 邮箱", imapHost: "imap.126.com", imapPort: 993, smtpHost: "smtp.126.com", smtpPort: 465, security: "tls" },
  { key: "custom", label: "自定义", imapHost: "", imapPort: 993, smtpHost: "", smtpPort: 465, security: "tls" },
];

export function AccountWizard() {
  const t = useT();
  const s = useStore();
  const [preset, setPreset] = React.useState<Preset>(PRESETS[0]);
  const [displayName, setDisplayName] = React.useState("");
  const [email, setEmail] = React.useState("");
  const [authType, setAuthType] = React.useState<AuthTypeStr>("app_password");
  const [secret, setSecret] = React.useState("");
  const [imapHost, setImapHost] = React.useState(PRESETS[0].imapHost);
  const [imapPort, setImapPort] = React.useState(String(PRESETS[0].imapPort));
  const [smtpHost, setSmtpHost] = React.useState(PRESETS[0].smtpHost);
  const [smtpPort, setSmtpPort] = React.useState(String(PRESETS[0].smtpPort));
  const [security, setSecurity] = React.useState<Security>(PRESETS[0].security);
  const [windowDays, setWindowDays] = React.useState("90");
  const [testing, setTesting] = React.useState(false);
  const [testResult, setTestResult] = React.useState<{
    imapOk: boolean; imapDetail: string; smtpOk: boolean; smtpDetail: string;
  } | null>(null);
  const [adding, setAdding] = React.useState(false);
  const [localErr, setLocalErr] = React.useState<string | null>(null);
  // R-20261221-001：添加账户→首同步分阶段进度反馈。
  // 阶段事件全部复用既有 SyncEvent 事件源（core Started/FolderSynced/MessageFetched/Cancelled，
  // 壳侧 EventBridge → `sync-event`），取消复用既有 cancel_sync 语义（安全终止、保留已拉取数据、
  // 账户不落幽灵态可重试）；TS 侧零协议零 SQL，只消费事件流（红线 2）。
  type WizardStage = "idle" | "adding" | "connecting" | "syncing" | "done" | "cancelled";
  const [stage, setStage] = React.useState<WizardStage>("idle");
  const [fetched, setFetched] = React.useState(0);
  const [cancelRequested, setCancelRequested] = React.useState(false);
  // 项目协调 16:37 补充指令：确定性进度条——FolderSynced 逐夹完成数 / 账户总夹数。
  // total 在添加成功后取自 listFolders（快照口径）；取不到 = null → 半确定条 + 「已收 N 封」。
  const [foldersDone, setFoldersDone] = React.useState(0);
  const [foldersTotal, setFoldersTotal] = React.useState<number | null>(null);
  const addedAccountIdRef = React.useRef<number | null>(null);

  // 账户上限判据必须读 core 真值（-1 = VIP 不限），不能用本地常量：
  // 否则 core 已放行、UI 仍拦住第 6 个账户（方案 §0 待修项 3）。
  const limit = s.effectiveLimit;
  const overLimit = limit >= 0 && s.accounts.length >= limit;

  // 激活/解除 VIP 可能发生在别的页面（设置页 VIP 卡），进向导时重拉一次，
  // 避免"刚激活完就来加账户"仍被旧值拦住。
  React.useEffect(() => {
    void s.refreshVipState();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const applyPreset = (p: Preset) => {
    setPreset(p);
    setImapHost(p.imapHost);
    setImapPort(String(p.imapPort));
    setSmtpHost(p.smtpHost);
    setSmtpPort(String(p.smtpPort));
    setSecurity(p.security);
    setTestResult(null);
  };

  const guideText =
    preset.key === "qq" ? t("wizard.qqGuide")
    : preset.key === "163" || preset.key === "126" ? t("wizard.163Guide")
    : null;

  const runTest = async () => {
    if (!email || !secret) {
      setLocalErr("请先填写邮箱地址与密码/授权码");
      return;
    }
    setTesting(true);
    setLocalErr(null);
    setTestResult(null);
    try {
      const r = await api.testConnection({
        imapHost,
        imapPort: Number(imapPort),
        smtpHost,
        smtpPort: Number(smtpPort),
        security,
        email,
        secret,
        authType,
      });
      setTestResult(r);
    } catch (e) {
      s.showError(e);
    } finally {
      setTesting(false);
    }
  };

  const stageText: string | null = (() => {
    switch (stage) {
      case "adding": return t("wizard.stageAdding");
      case "connecting": return t("wizard.stageConnecting");
      case "syncing": return t("wizard.stageSyncing", { n: String(fetched) });
      case "done": return t("wizard.stageDone", { n: String(fetched) });
      case "cancelled": return t("wizard.stageCancelled");
      default: return null;
    }
  })();

  /** 取消首同步（复用 cancel_sync：安全终止保留已拉取数据；取消后账户可重试不残留幽灵）。 */
  const cancelFirstSync = async () => {
    const id = addedAccountIdRef.current;
    if (id === null || cancelRequested) return;
    setCancelRequested(true);
    try {
      await api.cancelSync(id);
    } catch (e) {
      s.showError(e);
    }
  };

  const submit = async () => {
    if (!email || !secret || !imapHost || !smtpHost) {
      setLocalErr("请补全邮箱地址、密码/授权码与服务器地址");
      return;
    }
    setAdding(true);
    setLocalErr(null);
    setFetched(0);
    setFoldersDone(0);
    setFoldersTotal(null);
    setCancelRequested(false);
    setStage("adding");
    let unlisten: (() => void) | null = null;
    try {
      const accountId = await api.addAccount(
        {
          provider: "imap",
          authType,
          email,
          displayName: displayName || null,
          color: accountColorPalette[s.accounts.length % accountColorPalette.length],
          imapHost,
          imapPort: Number(imapPort),
          imapSecurity: security,
          smtpHost,
          smtpPort: Number(smtpPort),
          smtpSecurity: security,
          syncWindowDays: Number(windowDays) || 90,
        },
        secret,
      );
      addedAccountIdRef.current = accountId;
      // 总夹数快照：添加成功后账户文件夹已落库（core add_account 即建夹缓存）；
      // 取失败退半确定条（fetched 文案兜底），不阻断主流程。
      void api.listFolders(accountId).then((fs) => setFoldersTotal(fs.length)).catch(() => setFoldersTotal(null));
      // 订阅该账户的同步事件流，驱动阶段文案（connecting→syncing(已收 N 封)→done/cancelled）
      unlisten = await onSyncEvent((ev) => {
        if (ev.accountId !== accountId) return;
        if (ev.kind === "Started") setStage("connecting");
        else if (ev.kind === "FolderSynced") {
          setStage("syncing");
          setFoldersDone((n) => n + 1);
        }
        else if (ev.kind === "MessageFetched") {
          setStage("syncing");
          setFetched((n) => n + 1);
        } else if (ev.kind === "Cancelled") setStage("cancelled");
      });
      await s.refreshAccounts();
      // 首同步直接走编排通道（与收取进度小窗同一 sync_all_sequential 事件源）；
      // 向导保持打开展示阶段文案，完成后 closeWizard + 选中新账户
      await api.syncAllSequential([accountId]);
      setStage("done");
      s.closeWizard();
      await s.selectAccount(accountId);
    } catch (e) {
      // add_account 失败即回滚语义：门面凭据已 put 但账户未入库时无残留账户；
      // 失败提示直接呈现（core 无 delete_account，报告已列缺口）
      s.showError(e);
      setStage("idle");
    } finally {
      unlisten?.();
      setAdding(false);
      addedAccountIdRef.current = null;
    }
  };

  return (
    <div className="modal-mask">
      <div className="modal wizard" role="dialog" aria-label={t("wizard.title")}>
        <div className="m-head">
          <span>{t("wizard.title")}</span>
          <button className="ghost" onClick={s.closeWizard}>✕</button>
        </div>
        <div className="m-body">
          {/* W25 R-052：免费版账户数 5 上限——前置拦截态（表单整体替换）：
              提示 + jmail.vip Pro 升级引导（openExternal 走壳侧系统浏览器） */}
          {overLimit ? (
            <div className="wizard-limit">
              <div className="guide" style={{ borderColor: "var(--c-warning)", color: "var(--c-warning)" }}>
                🚫 {t("wizard.accountLimit")}
              </div>
              <div className="muted">{t("wizard.limitHint")}</div>
              <button
                className="primary"
                onClick={() => void api.openExternal("https://jmail.vip")}
              >
                ⭐ {t("wizard.proUpgrade")}
              </button>
            </div>
          ) : (
          <>
          <div className="compose-row">
            <label>{t("wizard.preset")}</label>
            <div style={{ display: "flex", gap: 8, flex: 1 }}>
              {PRESETS.map((p) => (
                <button
                  key={p.key}
                  className={preset.key === p.key ? "primary" : ""}
                  onClick={() => applyPreset(p)}
                >
                  {p.label}
                </button>
              ))}
            </div>
          </div>
          <div className="grid2">
            <div className="field">
              <label>{t("wizard.displayName")}</label>
              <input value={displayName} onChange={(e) => setDisplayName(e.target.value)} />
            </div>
            <div className="field">
              <label>{t("wizard.email")}</label>
              <input
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="user@example.com"
                autoComplete="off"
              />
            </div>
          </div>
          <div className="grid2">
            <div className="field">
              <label>{t("wizard.authType")}</label>
              <select
                value={authType}
                onChange={(e) => setAuthType(e.target.value as AuthTypeStr)}
              >
                <option value="app_password">{t("wizard.authAppPassword")}</option>
                <option value="password">{t("wizard.authPassword")}</option>
                <option value="oauth2" disabled>OAuth2（M1.5）</option>
              </select>
            </div>
            <div className="field">
              <label>{t("wizard.secret")}</label>
              <input
                type="password"
                value={secret}
                onChange={(e) => setSecret(e.target.value)}
                autoComplete="new-password"
              />
            </div>
          </div>
          {guideText && <div className="guide">💡 {guideText}</div>}
          <div className="grid2">
            <div className="field">
              <label>{t("wizard.imap")}</label>
              <input value={imapHost} onChange={(e) => setImapHost(e.target.value)} />
            </div>
            <div className="field">
              <label>Port</label>
              <input value={imapPort} onChange={(e) => setImapPort(e.target.value)} inputMode="numeric" />
            </div>
          </div>
          <div className="grid2">
            <div className="field">
              <label>{t("wizard.smtp")}</label>
              <input value={smtpHost} onChange={(e) => setSmtpHost(e.target.value)} />
            </div>
            <div className="field">
              <label>Port</label>
              <input value={smtpPort} onChange={(e) => setSmtpPort(e.target.value)} inputMode="numeric" />
            </div>
          </div>
          <div className="grid2">
            <div className="field">
              <label>{t("wizard.security")}</label>
              <select value={security} onChange={(e) => setSecurity(e.target.value as Security)}>
                <option value="tls">{t("wizard.secTls")}</option>
                <option value="starttls">{t("wizard.secStarttls")}</option>
                <option value="none">{t("wizard.secNone")}</option>
              </select>
            </div>
            <div className="field">
              <label>{t("wizard.window")}</label>
              <input value={windowDays} onChange={(e) => setWindowDays(e.target.value)} inputMode="numeric" />
            </div>
          </div>
          <div className="muted">{t("wizard.firstSyncNote", { n: windowDays || "90" })}</div>
          <div className="testline">
            <button onClick={() => void runTest()} disabled={testing}>
              {testing ? t("wizard.testing") : `🔌 ${t("wizard.testConn")}`}
            </button>
            {testResult && (
              <>
                <span className={testResult.imapOk ? "ok" : "fail"} title={testResult.imapDetail}>
                  {testResult.imapOk ? t("wizard.testImapOk") : t("wizard.testImapFail")} {testResult.imapDetail}
                </span>
                <span className={testResult.smtpOk ? "ok" : "fail"} title={testResult.smtpDetail}>
                  {testResult.smtpOk ? t("wizard.testSmtpOk") : t("wizard.testSmtpFail")} {testResult.smtpDetail}
                </span>
              </>
            )}
          </div>
          {localErr && <div style={{ color: "var(--c-danger)", fontSize: 13 }}>{localErr}</div>}
          {/* R-20261221-001：分阶段进度 + 取消（视觉零新色值，复用 muted/ghost 与既有令牌） */}
          {stageText && (
            <div className="testline" role="status">
              <span className="muted">{stageText}</span>
              {(stage === "connecting" || stage === "syncing") && (
                <button className="ghost" onClick={() => void cancelFirstSync()} disabled={cancelRequested}>
                  {cancelRequested ? t("wizard.cancelling") : t("wizard.cancelSync")}
                </button>
              )}
            </div>
          )}
          {/* 项目协调 16:37 补充指令：首同步真进度条——夹级确定条（FolderSynced/总夹数），
              total 取不到退半确定条（is-indeterminate 滚动）；类复用 updatebanner 同组 token，
              零新色值（styles.css 规则组追加 .wizard-progress 别名）。 */}
          {(stage === "connecting" || stage === "syncing") && (() => {
            const p = wizardProgress(foldersDone, foldersTotal);
            return (
              <span
                className="wizard-progress"
                role="progressbar"
                aria-label={t("wizard.stageSyncing", { n: String(fetched) })}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={p.indeterminate ? undefined : p.percent}
              >
                <span
                  className={`wizard-progress-fill ${p.indeterminate ? "is-indeterminate" : ""}`}
                  style={p.indeterminate ? undefined : { width: `${p.percent}%` }}
                />
              </span>
            );
          })()}
          </>
          )}
        </div>
        <div className="m-foot">
          <button className="primary" onClick={() => void submit()} disabled={adding || overLimit}>
            {adding ? t("wizard.adding") : `✚ ${t("wizard.add")}`}
          </button>
          <span className="muted">凭据经 DPAPI（Windows）加密落库，库整库 SQLCipher 加密</span>
        </div>
      </div>
    </div>
  );
}
