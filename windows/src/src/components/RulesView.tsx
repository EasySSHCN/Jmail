// 开发阶段 接线（相关改进 P1②）：过滤规则设置页——数据面 = core 门面五用例
//（rules_list/create/update/delete/toggle，壳命令 rules_*）；执行引擎 =
// core jmail-rules（sync 收信链已挂接：移动/标记已读/星标/删除，开发阶段 交付）。
// 表单模型 = 门面 RuleInput（条件 spec field/op/value 三元 + 动作 spec kind/param）；
// 设置页提供 from/subject/hasAttachment 三类条件 + 单动作（move/read/star/delete）。
import React from "react";
import { useT } from "../i18n";
import { useStore } from "../store";
import { decodeImapUtf7 } from "./format";
import type {
  RuleActionSpec,
  RuleConditionSpec,
  RuleInput,
  RuleRecord,
} from "../api/types";

/** 表单侧条件形态（UI 简化三分支；落库前投影为门面 spec） */
type FormCond =
  | { f: "from"; v: string }
  | { f: "subject"; v: string }
  | { f: "has_attachment" };

type FormAction =
  | { a: "move_to_folder"; folderId: number | null }
  | { a: "mark_read" }
  | { a: "mark_starred" }
  | { a: "delete_local" };

/** 门面条件 spec → 表单形态（未知字段/op 丢弃，宁缺勿滥） */
function condFromSpec(c: RuleConditionSpec): FormCond | null {
  if (c.field === "from" && (c.op === "contains") && c.value)
    return { f: "from", v: c.value };
  if (c.field === "subject" && (c.op === "contains") && c.value)
    return { f: "subject", v: c.value };
  if (c.field === "has_attachment") return { f: "has_attachment" };
  return null;
}

/** 门面动作 spec → 表单形态（取首动作；设置页单动作口径） */
function actionFromSpec(a: RuleActionSpec | undefined): FormAction {
  if (!a) return { a: "mark_read" };
  switch (a.kind) {
    case "move_to_folder":
      return { a: "move_to_folder", folderId: a.param ? Number(a.param) : null };
    case "mark_starred":
      return { a: "mark_starred" };
    case "delete_local":
      return { a: "delete_local" };
    default:
      return { a: "mark_read" };
  }
}

function condToSpec(c: FormCond): RuleConditionSpec {
  if (c.f === "has_attachment") return { field: "has_attachment", op: "equals", value: "true" };
  return { field: c.f, op: "contains", value: c.v.trim() };
}

function actionToSpec(a: FormAction): RuleActionSpec {
  switch (a.a) {
    case "move_to_folder":
      return { kind: "move_to_folder", param: a.folderId != null ? String(a.folderId) : null };
    case "mark_starred":
      return { kind: "mark_starred", param: null };
    case "delete_local":
      return { kind: "delete_local", param: null };
    default:
      return { kind: "mark_read", param: null };
  }
}

/** 条件摘要（列表行） */
function condLabel(t: (k: string) => string, c: FormCond): string {
  if (c.f === "has_attachment") return t("rules.condHasAttach");
  const fieldLabel = c.f === "from" ? t("rules.condFrom") : t("rules.condSubject");
  return `${fieldLabel} "${(c as { v: string }).v}"`;
}

/** 动作摘要（文件夹名实时解析） */
function actionLabel(
  t: (k: string) => string,
  a: FormAction,
  folderName: string | null,
): string {
  switch (a.a) {
    case "move_to_folder":
      return `${t("rules.actMove")}：${folderName ?? t("rules.selectFolder")}`;
    case "mark_read":
      return t("rules.actRead");
    case "mark_starred":
      return t("rules.actStar");
    case "delete_local":
      return t("rules.actDelete");
  }
}

/** 新建空表单 */
function blankForm(): { name: string; conds: FormCond[]; action: FormAction } {
  return {
    name: "",
    conds: [{ f: "from", v: "" }],
    action: { a: "mark_read" },
  };
}

/** 编辑表单（editing = "new" 新建 | RuleRecord 编辑；null 由父级关闭） */
function RuleForm({
  editing,
  onDone,
}: {
  editing: "new" | RuleRecord;
  onDone: () => void;
}) {
  const t = useT();
  const s = useStore();
  const isNew = editing === "new";
  const src = isNew ? blankForm() : {
    name: editing.name,
    conds: editing.conditions.map(condFromSpec).filter((c): c is FormCond => c != null),
    action: actionFromSpec(editing.actions[0]),
  };
  const [name, setName] = React.useState(src.name);
  const [conds, setConds] = React.useState<FormCond[]>(
    src.conds.length > 0 ? src.conds : [{ f: "from", v: "" }],
  );
  const [action, setAction] = React.useState<FormAction>(src.action);
  const [err, setErr] = React.useState("");

  const setCond = (i: number, c: FormCond) => {
    setConds(conds.map((x, j) => (j === i ? c : x)));
  };
  const addCond = () => {
    setConds([...conds, { f: "from", v: "" }]);
  };
  const removeCond = (i: number) => {
    setConds(conds.filter((_, j) => j !== i));
  };

  const save = async () => {
    const cleaned = conds.map(condToSpec);
    if (cleaned.length === 0) {
      setErr(t("rules.needCond"));
      return;
    }
    if (cleaned.some((c) => c.field !== "has_attachment" && !(c.value ?? "").trim())) {
      setErr(t("rules.needValue"));
      return;
    }
    if (action.a === "move_to_folder" && action.folderId == null) {
      setErr(t("rules.needFolder"));
      return;
    }
    // priority = 既有最大 +10（数值小者先执行；留插空隙）
    const nextPriority =
      (isNew ? s.rules : s.rules.filter((r) => r.id !== editing.id))
        .reduce((mx, r) => Math.max(mx, r.priority), 0) + 10;
    const input: RuleInput = {
      accountId: isNew ? null : editing.accountId,
      name: name.trim() || t("rules.unnamed"),
      priority: isNew ? nextPriority : editing.priority,
      trigger: "incoming",
      conditions: cleaned,
      actions: [actionToSpec(action)],
      stopProcessing: isNew ? false : editing.stopProcessing,
    };
    const ok = isNew ? await s.addRule(input) : await s.updateRule(editing.id, input);
    if (ok != null) onDone();
  };

  const folderOpts = s.folders;
  return (
    <div className="rule-form">
      <h4>{isNew ? t("rules.formNew") : t("rules.formEdit")}</h4>
      <div className="rule-cond">
        <span className="label">{t("rules.name")}</span>
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("rules.namePlaceholder")}
          style={{ flex: 1 }}
        />
      </div>
      <div className="muted">{t("rules.andHint")}</div>
      {conds.map((c, i) => (
        <div className="rule-cond" key={i}>
          <select
            value={c.f}
            onChange={(e) => {
              const f = e.target.value;
              setCond(i, f === "has_attachment" ? { f: "has_attachment" } : { f: f as "from" | "subject", v: "" });
            }}
          >
            <option value="from">{t("rules.condFrom")}</option>
            <option value="subject">{t("rules.condSubject")}</option>
            <option value="has_attachment">{t("rules.condHasAttach")}</option>
          </select>
          {c.f !== "has_attachment" && (
            <input
              value={c.v}
              onChange={(e) => setCond(i, { f: c.f as "from" | "subject", v: e.target.value })}
              placeholder={t("rules.condValue")}
              style={{ flex: 1 }}
            />
          )}
          {c.f === "has_attachment" && (
            <span className="muted" style={{ flex: 1 }}>{t("rules.condAttachNoValue")}</span>
          )}
          <button
            className="mini"
            disabled={conds.length <= 1}
            title={t("rules.removeCond")}
            onClick={() => removeCond(i)}
          >
            ✕
          </button>
        </div>
      ))}
      <div>
        <button className="ghost" onClick={addCond}>＋ {t("rules.addCond")}</button>
      </div>
      <div className="rule-cond">
        <span className="label">{t("rules.actionLabel")}</span>
        <select
          value={action.a}
          onChange={(e) => {
            const a = e.target.value;
            setAction(
              a === "move_to_folder"
                ? { a: "move_to_folder", folderId: null }
                : a === "mark_starred"
                  ? { a: "mark_starred" }
                  : a === "delete_local"
                    ? { a: "delete_local" }
                    : { a: "mark_read" },
            );
          }}
        >
          <option value="move_to_folder">{t("rules.actMove")}</option>
          <option value="mark_read">{t("rules.actRead")}</option>
          <option value="mark_starred">{t("rules.actStar")}</option>
          <option value="delete_local">{t("rules.actDelete")}</option>
        </select>
        {action.a === "move_to_folder" && (
          <select
            value={action.folderId ?? ""}
            onChange={(e) =>
              setAction({
                a: "move_to_folder",
                folderId: e.target.value === "" ? null : Number(e.target.value),
              })
            }
          >
            <option value="">{t("rules.selectFolder")}</option>
            {folderOpts.map((f) => (
              <option key={f.id} value={f.id}>
                {decodeImapUtf7(f.displayName || f.remoteName)}
              </option>
            ))}
          </select>
        )}
      </div>
      {s.folders.length === 0 && action.a === "move_to_folder" && (
        <div className="muted">{t("rules.needAccountFirst")}</div>
      )}
      {err && (
        <div className="muted" style={{ color: "var(--c-danger)" }}>{err}</div>
      )}
      <div style={{ display: "flex", gap: 8 }}>
        <button className="primary" onClick={() => void save()}>{t("rules.save")}</button>
        <button onClick={onDone}>{t("rules.cancel")}</button>
      </div>
    </div>
  );
}

/** 过滤规则卡（Tab 主体；数据面 = core 规则表） */
export function RulesView() {
  const t = useT();
  const s = useStore();
  const [editing, setEditing] = React.useState<"new" | RuleRecord | null>(null);
  const [confirmId, setConfirmId] = React.useState<number | null>(null);
  const [loaded, setLoaded] = React.useState(false);
  React.useEffect(() => {
    // Tab 首开加载/刷新（core 规则表权威态）
    void s.loadRules().then(() => setLoaded(true));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const folderNameOf = (folderId: number | null): string | null => {
    if (folderId == null) return null;
    const f = s.folders.find((x) => x.id === folderId);
    return f ? decodeImapUtf7(f.displayName || f.remoteName) : null;
  };

  const formOf = (r: RuleRecord): { conds: FormCond[]; action: FormAction } => ({
    conds: r.conditions.map(condFromSpec).filter((c): c is FormCond => c != null),
    action: actionFromSpec(r.actions[0]),
  });

  return (
    <div className="card">
      <h3>{t("rules.title")}</h3>
      <div className="muted" style={{ marginBottom: 8 }}>
        {t("rules.hint")}
      </div>
      {editing == null && (
        <div style={{ marginBottom: 8 }}>
          <button className="primary" onClick={() => setEditing("new")}>＋ {t("rules.new")}</button>
        </div>
      )}
      {editing != null && <RuleForm editing={editing} onDone={() => setEditing(null)} />}
      {editing == null && loaded && s.rules.length === 0 && (
        <div className="muted">{t("rules.empty")}</div>
      )}
      {editing == null &&
        s.rules.map((r) => {
          const { conds, action } = formOf(r);
          return (
            <div className="rule-row" key={r.id}>
              <input
                type="checkbox"
                checked={r.enabled}
                onChange={() => void s.toggleRule(r.id, !r.enabled)}
                aria-label={t("rules.enabled")}
                title={r.enabled ? t("rules.enabled") : t("rules.disabled")}
              />
              <b className={r.enabled ? "" : "muted"}>{r.name || t("rules.unnamed")}</b>
              <span className={r.enabled ? "rule-summary" : "rule-summary muted"}>
                {conds.map((c) => condLabel(t, c)).join(` ${t("rules.andJoin")} `) ||
                  t("rules.unnamed")}
              </span>
              <span className="rule-arrow">→</span>
              <span className={r.enabled ? "rule-summary" : "rule-summary muted"}>
                {actionLabel(t, action, folderNameOf(action.a === "move_to_folder" ? action.folderId : null))}
              </span>
              <span style={{ flex: 1 }} />
              <button className="mini" onClick={() => setEditing(r)}>{t("rules.edit")}</button>
              {confirmId === r.id ? (
                <>
                  <button
                    className="mini"
                    onClick={() => {
                      void s.removeRule(r.id);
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
                <button className="mini" onClick={() => setConfirmId(r.id)}>{t("rules.delete")}</button>
              )}
            </div>
          );
        })}
    </div>
  );
}
