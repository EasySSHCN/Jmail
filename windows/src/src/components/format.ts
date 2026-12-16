// 通用格式化（ReaderPane / ThreadList 共用；R-026 总大小人类可读）。
export function fmtSize(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(2)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

/** W35⑩：IMAP modified UTF-7（RFC 3501 §5.1.3）→ 可读名。
 *  转移/映射弹窗选项括号内原名可读化（如 `&UXZO1mWHTvZZOQ-/222` → `其他文件夹/222`）；
 *  无 `&` 直接原样返回；解码失败段原样保留（永不抛错）。 */
export function decodeImapUtf7(name: string): string {
  if (!name.includes("&")) return name;
  let out = "";
  let i = 0;
  while (i < name.length) {
    const ch = name[i];
    if (ch !== "&") {
      out += ch;
      i++;
      continue;
    }
    if (name[i + 1] === "-") {
      out += "&";
      i += 2;
      continue;
    }
    const end = name.indexOf("-", i + 1);
    if (end === -1) {
      out += name.slice(i);
      break;
    }
    const raw = name.slice(i + 1, end);
    // R-20261216-004：与 Rust 侧宽容解码同口径——段长 %4==1 非法；`,`→`/`；
    // 段内 `+`（标准 62 号）/`&`（modified 62 号残迹）都按 62 号接受。
    if (raw.length % 4 === 1) {
      out += name.slice(i, end + 1);
      i = end + 1;
      continue;
    }
    const b64 = raw.replace(/,/g, "/").replace(/&/g, "+");
    try {
      const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
      const bin = atob(padded);
      // UTF-16BE 码元流必须为偶数字节；奇数长度视为非法段，原样保留。
      if (bin.length % 2 !== 0) throw new Error("odd utf16 bytes");
      const codes: number[] = [];
      for (let j = 0; j + 1 < bin.length; j += 2) {
        codes.push((bin.charCodeAt(j) << 8) | bin.charCodeAt(j + 1));
      }
      out += String.fromCharCode(...codes);
    } catch {
      out += name.slice(i, end + 1);
    }
    i = end + 1;
  }
  return out;
}
