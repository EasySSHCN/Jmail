// 行为验证：阅读器远程图片 UI 显示条件 + 阻断提示三条语言文案（项目负责人 0.8.18 反馈）。
// 被测 = 真实 src/readerRemote.ts（ReaderPane/ReaderWindow JSX 直接消费）
//        + 真实 src/i18n.ts 的 translate()。
import { hasBlockedRemoteImages, shouldShowRemoteImageControls } from "../src/readerRemote";
import { translate } from "../src/i18n";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

// ── ① 纯文本邮件（safeHtml 不存在）→ 不显示按钮/提示条 ──────────────────────
check(
  "①a 纯文本邮件 safeHtml=null/undefined/空串 → 不显示远程图片控件",
  !hasBlockedRemoteImages(null) &&
    !hasBlockedRemoteImages(undefined) &&
    !hasBlockedRemoteImages("") &&
    !shouldShowRemoteImageControls(null) &&
    !shouldShowRemoteImageControls(undefined) &&
    !shouldShowRemoteImageControls(""),
);

// ── ② 无远程图片的 HTML 邮件 → 不显示 ─────────────────────────────────────────
check(
  "①b HTML 无远程图片（普通正文/内联 cid/外链）→ 不显示远程图片控件",
  !shouldShowRemoteImageControls("<p>Hello <b>world</b></p>") &&
    !shouldShowRemoteImageControls('<img src="cid:logo@example" alt="logo">') &&
    !shouldShowRemoteImageControls('<a href="https://example.test/">link</a>') &&
    // 链接的 data-jurl（前端 render 时才改写）不是图片：不得误触图片控件
    !shouldShowRemoteImageControls('<a data-jurl="https://example.test/">link</a>'),
);

// ── ③ HTML 含被阻断远程图片（<img data-jurl>）→ 才显示 ───────────────────────
check(
  "①c HTML 含远程图片（<img data-jurl>）→ 显示按钮与提示条",
  hasBlockedRemoteImages('<img src="x" data-jurl="https://track.test/p.png">') &&
    shouldShowRemoteImageControls('<p>x</p><img data-jurl="https://cdn.test/a.png" alt="a">') &&
    // 属性大小写与顺序无关
    shouldShowRemoteImageControls('<IMG ALT="a" DATA-JURL="https://cdn.test/a.png">') &&
    // 多图中仅一张远程也算
    shouldShowRemoteImageControls('<img src="cid:a"><img data-jurl="https://cdn.test/b.png">'),
);

// ── ④ 提示文案：三语同步人话，不含规范条款号 ────────────────────────────────
const langs = ["zh", "zh-TW", "en"] as const;
for (const lang of langs) {
  const s = translate(lang, "reader.imagesBlocked");
  check(
    `②a ${lang} 提示文案为普通人话且不含条款号（07/§13）`,
    s.length > 0 &&
      !/07/.test(s) &&
      !/§\s*13/.test(s) &&
      !s.includes("reader.imagesBlocked") &&
      s !== "reader.imagesBlocked",
    s,
  );
  // 旧「本邮件为纯文本，无内嵌远程图片」无用说明已移除（不再先给按钮再弹无图说明）
  check(
    `②b ${lang} 无用的 imagesNone 说明键已移除`,
    translate(lang, "reader.imagesNone") === "reader.imagesNone",
  );
}
check(
  "②c zh 文案含「隐私/图片」且为阻止加载网络图片的人话",
  /隐私/.test(translate("zh", "reader.imagesBlocked")) &&
    /图片/.test(translate("zh", "reader.imagesBlocked")) &&
    /阻止加载/.test(translate("zh", "reader.imagesBlocked")),
  translate("zh", "reader.imagesBlocked"),
);
check(
  "②d zh-TW 文案同步（隱私/圖片/網路）",
  /隱私/.test(translate("zh-TW", "reader.imagesBlocked")) &&
    /圖片/.test(translate("zh-TW", "reader.imagesBlocked")) &&
    /網路/.test(translate("zh-TW", "reader.imagesBlocked")),
  translate("zh-TW", "reader.imagesBlocked"),
);
check(
  "②e en 文案同步（privacy/images）",
  /privacy/i.test(translate("en", "reader.imagesBlocked")) &&
    /images/i.test(translate("en", "reader.imagesBlocked")),
  translate("en", "reader.imagesBlocked"),
);

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
