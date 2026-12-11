/**
 * 发送配额表（按发件域取服务商单封上限）——审计 P0 补齐项。
 *
 * 审计证据：`docs/audit-harmony-m3.md` §2「大附件提示（>服务器限额）」判 C —
 * 此前只有客户端上限（`pages/Index.ets` 的 MAX_ATTACH_BYTES=10MB / MAX_ATTACH_TOTAL_BYTES=20MB），
 * `serverLimit`/`smtpLimit`/账号配额相关信号全仓 0 命中；超限只能在 SMTP 投递阶段失败，
 * 用户看不到「163 是 20MB、Gmail 是 25MB」这类差异。
 *
 * 本模块把「服务商配额」变成可计算的一等信号，供发送前置校验取
 * **min(客户端上限, 服务商配额)**，并让超限文案能分别指出是哪一条被突破。
 *
 * 口径：纯常量表 + 纯函数（无 IO / 无 UI / 无状态），可在任意 ArkTS 侧复用与单测。
 * 表内数值为各服务商公开的单封邮件上限（含编码后体积的通行口径，取值保守同其官网帮助页）：
 *   gmail.com 25MB / 163.com 20MB / 126.com 20MB / qq.com 20MB / foxmail.com 20MB /
 *   outlook.com 20MB / hotmail.com 20MB / 其余（含企业自建 SMTP）默认 25MB。
 */

/** 1MB 基数（与服务端/客户端上限统一用 1024 进制，避免 10^6 与 2^20 混算）。 */
export const QUOTA_MB: number = 1024 * 1024;

/** 未识别域（自建/企业邮）的默认单封上限。 */
export const DEFAULT_QUOTA_BYTES: number = 25 * QUOTA_MB;

/** 默认配额展示名（非品牌域按协议名标）；品牌名不翻译。 */
const DEFAULT_QUOTA_LABEL: string = 'SMTP';

/** 限额来源：客户端上限。 */
export const LIMIT_SOURCE_CLIENT: string = 'client';
/** 限额来源：服务商配额。 */
export const LIMIT_SOURCE_PROVIDER: string = 'provider';

/** 服务商配额（展示名 + 单封上限字节）。 */
export interface ProviderQuota {
  label: string;
  limitBytes: number;
}

/** 生效上限解析结果（min(客户端, 服务商) + 归因，供文案分支使用）。 */
export interface EffectiveLimit {
  /** 生效上限（字节）= min(clientBytes, providerBytes)。 */
  bytes: number;
  /** LIMIT_SOURCE_CLIENT | LIMIT_SOURCE_PROVIDER。 */
  source: string;
  /** 服务商展示名（Gmail/163/QQ/Foxmail/Outlook/SMTP）。 */
  providerLabel: string;
  /** 服务商单封上限（字节）。 */
  providerBytes: number;
  /** 客户端上限（字节，入参原样回带）。 */
  clientBytes: number;
}

/** 配额规则行（domain 精确匹配或按子域后缀匹配；表序先命中先返回）。 */
class QuotaRule {
  domain: string = '';
  label: string = '';
  limitBytes: number = DEFAULT_QUOTA_BYTES;

  constructor(domain: string, label: string, mb: number) {
    this.domain = domain;
    this.label = label;
    this.limitBytes = mb * QUOTA_MB;
  }
}

/** 配额表（顺序即优先级；同族别名紧邻，便于人读）。 */
const QUOTA_RULES: QuotaRule[] = [
  new QuotaRule('gmail.com', 'Gmail', 25),
  new QuotaRule('googlemail.com', 'Gmail', 25),
  new QuotaRule('163.com', '163', 20),
  new QuotaRule('126.com', '126', 20),
  new QuotaRule('qq.com', 'QQ', 20),
  new QuotaRule('foxmail.com', 'Foxmail', 20),
  new QuotaRule('outlook.com', 'Outlook', 20),
  new QuotaRule('hotmail.com', 'Hotmail', 20),
  new QuotaRule('live.com', 'Outlook', 20)
];

/** 地址 → 域名（取最后一个 @ 之后；小写、去空白与尾部点）。无法解析出域时回空串。 */
export function domainOfAddress(addr: string): string {
  const text = addr.trim();
  const at = text.lastIndexOf('@');
  if (at < 0 || at === text.length - 1) {
    return '';
  }
  let d = text.slice(at + 1).trim().toLowerCase();
  while (d.endsWith('.')) {
    d = d.slice(0, d.length - 1);
  }
  return d;
}

/** 域名是否命中规则（精确等值 或 「.规则域」子域后缀，如 vip.qq.com → qq.com）。 */
function domainMatches(domain: string, ruleDomain: string): boolean {
  return domain === ruleDomain || domain.endsWith('.' + ruleDomain);
}

/** 域名 → 服务商配额（未命中走默认 25MB / SMTP）。 */
export function quotaForDomain(domain: string): ProviderQuota {
  const d = domain.trim().toLowerCase();
  if (d !== '') {
    for (let i = 0; i < QUOTA_RULES.length; i++) {
      const rule = QUOTA_RULES[i];
      if (domainMatches(d, rule.domain)) {
        const hit: ProviderQuota = { label: rule.label, limitBytes: rule.limitBytes };
        return hit;
      }
    }
  }
  const fallback: ProviderQuota = { label: DEFAULT_QUOTA_LABEL, limitBytes: DEFAULT_QUOTA_BYTES };
  return fallback;
}

/** 邮箱地址 → 服务商配额（发件人地址优先；地址缺失时按默认配额）。 */
export function quotaForAddress(addr: string): ProviderQuota {
  return quotaForDomain(domainOfAddress(addr));
}

/**
 * 生效上限 = min(客户端上限, 服务商配额)，并归因。
 *
 * 并列（providerBytes === clientBytes）时归因到服务商：外域配额是用户改不动的那一条，
 * 提示指向它更可执行（去压缩附件/换渠道），指向「应用上限」会让用户白折腾设置。
 */
export function resolveSendLimit(clientBytes: number, email: string): EffectiveLimit {
  const quota = quotaForAddress(email);
  const providerWins = quota.limitBytes <= clientBytes;
  const limit: EffectiveLimit = {
    bytes: providerWins ? quota.limitBytes : clientBytes,
    source: providerWins ? LIMIT_SOURCE_PROVIDER : LIMIT_SOURCE_CLIENT,
    providerLabel: quota.label,
    providerBytes: quota.limitBytes,
    clientBytes: clientBytes
  };
  return limit;
}

/** 是否由服务商配额卡住（文案分支用）。 */
export function isProviderBound(limit: EffectiveLimit): boolean {
  return limit.source === LIMIT_SOURCE_PROVIDER;
}

/** 字节 → 配额展示串（整 MB 不带小数，避免「25.0 MB」这类噪音；表外值回落到一位小数）。 */
export function formatQuota(bytes: number): string {
  const mb = bytes / QUOTA_MB;
  if (Math.abs(mb - Math.round(mb)) < 0.001) {
    return `${Math.round(mb)} MB`;
  }
  return `${mb.toFixed(1)} MB`;
}
