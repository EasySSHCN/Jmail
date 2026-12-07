// 撰写预填构造（R-20261203-010 工具栏与阅读窗共用）：Re:/Fw: 主题 + 净文本引用块
// （分隔线上方引用，ReaderPane 原口径；replyAll = From + To/Cc 去重去自己）。
// W28 R-085③：mode/sourceMessageId/sourceAttachments——回复/转发弹窗勾选
// 「带原邮件附件」（默认不带）时按元数据拉取原附件字节随发送。
import { MsgFlags, type MessageDto } from "../api/types";
import type { ComposeInit } from "../store";

export function quoteOf(body: string): string {
  return (
    "\n\n---- 引用原文 ----\n" +
    body
      .split("\n")
      .map((l) => `> ${l}`)
      .join("\n")
  );
}

export function toReplyInit(m: MessageDto): ComposeInit {
  return {
    accountId: m.accountId,
    to: [m.fromText],
    subject: m.subject ? `Re: ${m.subject}` : "Re:",
    quote: quoteOf(m.bodyText),
    mode: "reply",
    sourceMessageId: m.id,
    sourceAttachments: m.attachments,
  };
}

export function toForwardInit(m: MessageDto): ComposeInit {
  return {
    accountId: m.accountId,
    to: [],
    subject: m.subject ? `Fw: ${m.subject}` : "Fw:",
    quote: quoteOf(m.bodyText),
    mode: "forward",
    sourceMessageId: m.id,
    sourceAttachments: m.attachments,
  };
}

/** 回复全部：From + 原收件人（To/Cc）去重合并，剔除本账户自身地址 */
export function toReplyAllInit(m: MessageDto, ownEmails: string[]): ComposeInit {
  const own = new Set(ownEmails.map((e) => e.toLowerCase()));
  const parts = [m.fromText, ...m.recipients.split(",").map((x) => x.trim())];
  const seen = new Set<string>();
  const to: string[] = [];
  for (const p of parts) {
    const key = p.toLowerCase();
    if (!p || own.has(key) || seen.has(key)) continue;
    seen.add(key);
    to.push(p);
  }
  return {
    accountId: m.accountId,
    to,
    subject: m.subject ? `Re: ${m.subject}` : "Re:",
    quote: quoteOf(m.bodyText),
    mode: "replyAll",
    sourceMessageId: m.id,
    sourceAttachments: m.attachments,
  };
}

/** 是否已答（ANSWERED 位，工具栏可据此切换文案——当前统一 Re: 前缀即可） */
export function isAnswered(m: MessageDto): boolean {
  return (m.flags & MsgFlags.ANSWERED) !== 0;
}
