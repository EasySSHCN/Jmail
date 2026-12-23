// W11：共享分页条（开发环境 级三要素规范——R-20261204-006 附件分页 / R-20261204-013 列表分页共用）。
// ①「当前显示第 X - Y 条 · 共 Z 条 · 第 P / N 页」②« 首页 · ‹ 上一页 · 页码（…折叠）· 下一页 › · 末页 »
// ③每页条数下拉（可选集 + 记忆由调用方持久化）。
import { useT } from "../i18n";

/** 页码窗口（常见折叠算法）：≤7 页全显；否则 首页 + … + 当前 ±1 窗口（边界饱满
 * 收缩至 3 位）+ … + 末页。null = 省略号槽。 */
export function pageItems(cur: number, total: number): (number | null)[] {
  if (total <= 7) return Array.from({ length: total }, (_, i) => i + 1);
  let s = Math.max(2, cur - 1);
  let e = Math.min(total - 1, cur + 1);
  if (s <= 3) {
    s = 2;
    e = Math.min(total - 1, 4);
  }
  if (e >= total - 2) {
    e = total - 1;
    s = Math.max(2, total - 3);
  }
  const items: (number | null)[] = [1];
  if (s > 2) items.push(null);
  for (let p = s; p <= e; p++) items.push(p);
  if (e < total - 1) items.push(null);
  items.push(total);
  return items;
}

export function PagerBar({
  pageZeroBased,
  pages,
  total,
  from,
  to,
  onPage,
  perPage,
  perOptions,
  onPerPage,
  showingKey,
  perLabelKey,
  perUnitKey,
}: {
  pageZeroBased: number;
  pages: number;
  total: number;
  from: number;
  to: number;
  onPage: (zeroBased: number) => void;
  perPage: number;
  perOptions: number[];
  onPerPage: (n: number) => void;
  showingKey: string;
  perLabelKey: string;
  perUnitKey: string;
}) {
  const t = useT();
  const cur = pageZeroBased + 1;
  const items = pageItems(cur, pages);
  const perWrap = (
    <span className="att-perwrap">
      <span className="muted">{t(perLabelKey)}</span>
      <select
        className="att-perselect"
        value={perPage}
        onChange={(e) => onPerPage(Number(e.target.value))}
      >
        {perOptions.map((n) => (
          <option key={n} value={n}>
            {n}
          </option>
        ))}
      </select>
      <span className="muted">{t(perUnitKey)}</span>
    </span>
  );
  return (
    <div className="att-pager">
      <span className="att-showing">
        {t(showingKey, { from, to, total, cur, pages })}
      </span>
      <span className="att-pager-ctrl">
        <button className="att-dl" disabled={pageZeroBased <= 0} onClick={() => onPage(0)} title={t("reader.attFirst")}>
          « {t("reader.attFirst")}
        </button>
        <button
          className="att-dl"
          disabled={pageZeroBased <= 0}
          onClick={() => onPage(pageZeroBased - 1)}
        >
          ‹ {t("reader.attPrev")}
        </button>
        {items.map((p, i) =>
          p == null ? (
            <span key={`gap${i}`} className="att-pgap">
              …
            </span>
          ) : (
            <button
              key={p}
              className={p === cur ? "att-pbtn on" : "att-pbtn"}
              onClick={() => onPage(p - 1)}
            >
              {p}
            </button>
          ),
        )}
        <button
          className="att-dl"
          disabled={pageZeroBased >= pages - 1}
          onClick={() => onPage(pageZeroBased + 1)}
        >
          {t("reader.attNext")} ›
        </button>
        <button
          className="att-dl"
          disabled={pageZeroBased >= pages - 1}
          onClick={() => onPage(pages - 1)}
          title={t("reader.attLast")}
        >
          {t("reader.attLast")} »
        </button>
        {perWrap}
      </span>
    </div>
  );
}
