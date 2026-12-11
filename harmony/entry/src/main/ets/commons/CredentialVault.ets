/**
 * CredentialVault —— 主密码（DB 解锁口令）持久化（H1 / R-20261211-004）。
 *
 * 背景（审计缺口）：`JmailRepository.init(dataDir)` 单参调用 → core 走 EphemeralStore
 * 内存档（api.rs:27「None + ohos → 门面内存档，重启即弃」），冷启丢全部数据。
 * 传 masterPassword 后 core 走 PortableStore + secrets.enc + 持久 SQLCipher 库
 * （keystoreKind = "portable-master-password"）。
 *
 * 存储选型（Asset Store Kit 为凭据唯一权威；Preferences 只做显式降级）：
 *   ① 首选 @kit.AssetStoreKit：alias `jmail_master_pw`，32 字节随机密钥存 `Tag.SECRET`，
 *      `Tag.ACCESSIBILITY` 控锁屏可达性，`Tag.DATA_LABEL_NORMAL_1` 打标（来源/版本）。
 *   ② 降级 @kit.ArkData preferences（文件 'jmail_secrets'，键 `jmail_master_pw_fallback`）：
 *      仅当 Asset 服务不可用/能力不支持时使用，并把 hilog.warn **明示**
 *      「降级：凭据进 Preferences」（About / 诊断包显示实际来源 kindLabel()）。
 *
 * 顺序纪律（关键，防"同一台机两把钥匙 → 既有库打不开"）：
 *   Preferences 兜底记录**优先读取**——一旦某次运行降级写进了 Preferences，此后即使
 *   Asset 恢复可用也必须继续用同一把口令，否则 SQLCipher 库无法解密（数据等于丢失）。
 *   因此写入顺序是「先查兜底 → 再查 Asset → 都没有才新建」，绝不在兜底存在时新建 Asset 条目。
 *
 * 异常语义（错误码取自 sdk d.ts @ohos.security.asset.d.ts:1086-1132）：
 *   - NOT_FOUND(24000002)：条目被删/从未写入 → 重建（重建会把后果写进 hilog.warn 与
 *     stateNote()，绝不假装"一切正常"）。
 *   - ACCESS_DENIED(24000004)：需要用户认证 → preQuery → query → postQuery 三段式补一次。
 *   - SERVICE_UNAVAILABLE(24000001)/UNSUPPORTED(24000017)/PERMISSION_DENIED(201)：
 *     Asset 能力不可用 → 显式降级 Preferences。
 *   - 其它（如 24000005 锁屏状态不匹配）：抛 JmailError 原文（**不做口令替换**——
 *     替换等于换钥匙，宁可不启动也不能打开错库）。
 */

import { asset } from '@kit.AssetStoreKit';
import { cryptoFramework } from '@kit.CryptoArchitectureKit';
import { util } from '@kit.ArkTS';
import { preferences } from '@kit.ArkData';
import { Context } from '@kit.AbilityKit';
import { fileIo as fs } from '@kit.CoreFileKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

import { JmailError } from './core/JmailRepository';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'CredentialVault';

/** Asset 别名（字节形式见 aliasBytes()）。 */
const ASSET_ALIAS: string = 'jmail_master_pw';
/** 自定义标签（来源/版本，无完整性保护档：无 Tag.DATA_LABEL_NORMAL_1 的写入约束）。 */
const DATA_LABEL: string = 'jmail:master-password:v1';
/** 主密码长度（32 字节随机 → base64 44 字符交给 core 做 Argon2id 派生）。 */
const SECRET_BYTES: number = 32;

/** Preferences 降级文件与键（与 ThemePrefs/NotifyPrefs 的 'jmail_prefs' 分开，避免误清）。 */
const PREFS_NAME: string = 'jmail_secrets';
const KEY_FALLBACK: string = 'jmail_master_pw_fallback';

/** Asset 错误码（@ohos.security.asset.d.ts:1086-1132 / :1244）。 */
const ERR_PERMISSION_DENIED: number = 201;
const ERR_SERVICE_UNAVAILABLE: number = 24000001;
const ERR_NOT_FOUND: number = 24000002;
const ERR_DUPLICATED: number = 24000003;
const ERR_ACCESS_DENIED: number = 24000004;
const ERR_UNSUPPORTED: number = 24000017;

/** 口令来源（About / 诊断包据此如实显示，不粉饰）。 */
const KIND_ASSET: string = 'asset-store';
const KIND_PREFS: string = 'preferences-fallback';
const KIND_NONE: string = '';

export class CredentialVault {
  private static cached: string = '';
  private static kind: string = KIND_NONE;
  private static note: string = '';
  /** 单飞：EntryAbility 与 Index.bootstrap 并发调用只跑一次（同 JmailRepository.init 纪律）。 */
  private static inflight: Promise<string> | null = null;

  /**
   * 取得（必要时创建）本机主密码。
   *
   * @param context Ability/应用上下文（Asset 与 Preferences 均按应用沙箱归属）。
   * @returns base64(32B) 口令串；同一台机同一份数据恒返回同一串。
   */
  static async ensure(context: Context): Promise<string> {
    if (CredentialVault.cached !== '') {
      return CredentialVault.cached;
    }
    if (CredentialVault.inflight !== null) {
      return CredentialVault.inflight;
    }
    const job: Promise<string> = (async (): Promise<string> => {
      const fromFallback = CredentialVault.readFallback(context);
      if (fromFallback !== '') {
        // 兜底记录存在 = 本机此前的口径就是 Preferences，必须沿用（换钥匙 = 库打不开）
        CredentialVault.settle(fromFallback, KIND_PREFS, '沿用 Preferences 兜底口令');
        return fromFallback;
      }
      const fromAsset = await CredentialVault.readOrCreateAsset(context);
      if (fromAsset !== '') {
        return fromAsset;
      }
      // readOrCreateAsset 判定 Asset 不可用：显式降级并把口令落 Preferences
      const created = CredentialVault.randomSecret();
      CredentialVault.writeFallback(context, created);
      CredentialVault.settle(created, KIND_PREFS, 'Asset 不可用，已降级 Preferences');
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, '降级：凭据进 Preferences（kind=%{public}s）', KIND_PREFS);
      return created;
    })();
    CredentialVault.inflight = job;
    try {
      return await job;
    } finally {
      CredentialVault.inflight = null;
    }
  }

  /** 实际口令来源（'asset-store' | 'preferences-fallback' | '' 未初始化；UI 如实展示）。 */
  static kindLabel(): string {
    return CredentialVault.kind;
  }

  /** 最近一次判定的附加说明（降级/重建原因；空串 = 正常）。 */
  static stateNote(): string {
    return CredentialVault.note;
  }

  /** 仅供诊断/测试复位内存缓存（不动已落盘的凭据）。 */
  static resetCache(): void {
    CredentialVault.cached = '';
    CredentialVault.kind = KIND_NONE;
    CredentialVault.note = '';
    CredentialVault.inflight = null;
  }

  // ── Asset Store 通道 ──

  /**
   * 读 Asset；不存在则创建并返回新口令。
   * 返回空串 = Asset 能力不可用（调用方降级）；其它异常抛出（不替换口令）。
   */
  private static async readOrCreateAsset(context: Context): Promise<string> {
    // 系统能力门禁（d.ts @syscap SystemCapability.Security.Asset）：能力缺失直接走显式降级，
    // 不在不支持该能力的设备上试探调用（避免把"不支持"混成"读取失败"）。
    if (!canIUse('SystemCapability.Security.Asset')) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG,
        'canIUse(SystemCapability.Security.Asset) = false → degrade to Preferences');
      CredentialVault.note = 'Asset syscap 不可用';
      return '';
    }
    try {
      const found = await CredentialVault.queryAsset(context);
      if (found !== '') {
        CredentialVault.settle(found, KIND_ASSET, '');
        return found;
      }
    } catch (e) {
      const code = CredentialVault.codeOf(e);
      if (code === ERR_ACCESS_DENIED) {
        // 需要用户认证：preQuery → query → postQuery 三段式补一次（d.ts:270-299/363/420）
        const viaAuth = await CredentialVault.queryAssetWithAuth(context);
        if (viaAuth !== '') {
          CredentialVault.settle(viaAuth, KIND_ASSET, '');
          return viaAuth;
        }
        // 认证读取仍失败：**不得**走重建（会生成第二把钥匙 → 既有库彻底打不开），
        // 按可诊断的失败上抛，由启动错误卡如实呈现。
        throw new JmailError(`凭据库需要用户认证且读取失败（code=${code}）：`
          + CredentialVault.msgOf(e));
      } else if (code === ERR_NOT_FOUND) {
        // 条目被删/从未写入 → 走下面重建（后果显式留痕）
      } else if (code === ERR_SERVICE_UNAVAILABLE || code === ERR_UNSUPPORTED
        || code === ERR_PERMISSION_DENIED) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'asset query unavailable code=%{public}d msg=%{public}s',
          code, CredentialVault.msgOf(e));
        CredentialVault.note = `Asset 不可用（code=${code}）`;
        return '';
      } else {
        // 例如 24000005 锁屏状态不匹配：绝不换钥匙，原文抛出由 UI 上浮
        throw new JmailError(`凭据库读取失败（code=${code}）：${CredentialVault.msgOf(e)}`);
      }
    }
    // 重建：生成新口令写入 Asset。
    // 这一支只有两种成因：①首装从未写入 ②系统凭据条目被删（如「应用数据/凭据」被清理）。
    // ②的后果必须说清楚：既有 SQLCipher 库用旧口令加密，新口令打不开 → 历史数据不可读，
    // 只能从备份恢复。绝不静默假装"一切正常"。
    const dbExists = CredentialVault.dbExists(context);
    if (dbExists) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG,
        'asset entry missing while jmail.db exists → rebuild master password; the existing DB can no longer be decrypted (restore from backup)');
      CredentialVault.note = '资产条目缺失，已重建主密码（历史库不可解密）';
    } else {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'first run: create asset master password');
    }
    const secret = CredentialVault.randomSecret();
    try {
      await CredentialVault.addAsset(context, secret);
      CredentialVault.settle(secret, KIND_ASSET, '');
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'asset secret created (alias=%{public}s)', ASSET_ALIAS);
      return secret;
    } catch (e) {
      const code = CredentialVault.codeOf(e);
      if (code === ERR_DUPLICATED) {
        // 并发写入竞态：对方已建 → 直接读回；读不回也不得降级（否则换钥匙）
        const again = await CredentialVault.queryAsset(context);
        if (again !== '') {
          CredentialVault.settle(again, KIND_ASSET, '');
          return again;
        }
        throw new JmailError(`凭据条目已存在但读取失败（code=${code}）：`
          + CredentialVault.msgOf(e));
      }
      if (code === ERR_SERVICE_UNAVAILABLE || code === ERR_UNSUPPORTED
        || code === ERR_PERMISSION_DENIED) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'asset add unavailable code=%{public}d msg=%{public}s',
          code, CredentialVault.msgOf(e));
        CredentialVault.note = `Asset 写入失败（code=${code}）`;
        return '';
      }
      throw new JmailError(`凭据库写入失败（code=${code}）：${CredentialVault.msgOf(e)}`);
    }
  }

  /** 查询单个条目（RETURN_TYPE=ALL 才会回明文 SECRET，d.ts:644-654/1004）。 */
  private static async queryAsset(context: Context): Promise<string> {
    const query: asset.AssetMap = new Map<asset.Tag, asset.Value>();
    query.set(asset.Tag.ALIAS, CredentialVault.bytes(ASSET_ALIAS));
    query.set(asset.Tag.RETURN_TYPE, asset.ReturnType.ALL);
    const rows: Array<asset.AssetMap> = await asset.query(query);
    if (rows.length === 0) {
      return ''; // 实测语义：未找到一般抛 NOT_FOUND，空数组按"没有"处理
    }
    const secret = rows[0].get(asset.Tag.SECRET);
    if (secret instanceof Uint8Array) {
      return new util.Base64Helper().encodeToStringSync(secret);
    }
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'asset row without SECRET (alias=%{public}s)', ASSET_ALIAS);
    return '';
  }

  /** 需要用户认证时的三段式（preQuery 取 challenge → query → postQuery 释放 handle）。 */
  private static async queryAssetWithAuth(context: Context): Promise<string> {
    const query: asset.AssetMap = new Map<asset.Tag, asset.Value>();
    query.set(asset.Tag.ALIAS, CredentialVault.bytes(ASSET_ALIAS));
    query.set(asset.Tag.RETURN_TYPE, asset.ReturnType.ALL);
    // postQuery 的 handle 是 AssetMap（d.ts:420），承载 preQuery 返回的 challenge
    const handle: asset.AssetMap = new Map<asset.Tag, asset.Value>();
    let armed = false;
    try {
      const challenge: Uint8Array = await asset.preQuery(query);
      handle.set(asset.Tag.AUTH_CHALLENGE, challenge);
      armed = true;
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'asset preQuery ok, retry query with auth');
      const rows: Array<asset.AssetMap> = await asset.query(query);
      if (rows.length === 0) {
        return '';
      }
      const secret = rows[0].get(asset.Tag.SECRET);
      return secret instanceof Uint8Array
        ? new util.Base64Helper().encodeToStringSync(secret) : '';
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'asset auth query failed code=%{public}d msg=%{public}s',
        CredentialVault.codeOf(e), CredentialVault.msgOf(e));
      return '';
    } finally {
      if (armed) {
        try {
          await asset.postQuery(handle);
        } catch (e) {
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'asset postQuery failed: %{public}s',
            CredentialVault.msgOf(e));
        }
      }
    }
  }

  /**
   * 写入条目。
   *
   * ACCESSIBILITY 取值说明（**与需求文字的显式偏离，理由如下**）：
   *   sdk d.ts 的 Accessibility 只有 DEVICE_POWERED_ON/DEVICE_FIRST_UNLOCKED/DEVICE_UNLOCKED
   *   （@ohos.security.asset.d.ts:488-517），没有需求里写的 `UNLOCKED`。若取 DEVICE_UNLOCKED，
   *   锁屏期间 SyncWorkAbility（独立进程、周期兜底收信）取不到主密码 → 后台收信整体失效；
   *   故取 DEVICE_FIRST_UNLOCKED（开机后首次解锁即可读，d.ts:497-506），保住后台收信可用性。
   */
  private static async addAsset(context: Context, secretB64: string): Promise<void> {
    const secretBytes = new util.Base64Helper().decodeSync(secretB64);
    const attrs: asset.AssetMap = new Map<asset.Tag, asset.Value>();
    attrs.set(asset.Tag.ALIAS, CredentialVault.bytes(ASSET_ALIAS));
    attrs.set(asset.Tag.SECRET, secretBytes);
    attrs.set(asset.Tag.ACCESSIBILITY, asset.Accessibility.DEVICE_FIRST_UNLOCKED);
    attrs.set(asset.Tag.DATA_LABEL_NORMAL_1, CredentialVault.bytes(DATA_LABEL));
    await asset.add(attrs);
  }

  // ── Preferences 降级通道 ──

  private static readFallback(context: Context): string {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const v = prefs.getSync(KEY_FALLBACK, '');
      if (typeof v === 'string' && v !== '') {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG,
          '降级：凭据进 Preferences（沿用账号主密码兜底记录，长度=%{public}d）', v.length);
        return v;
      }
      return '';
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'readFallback failed: %{public}s', CredentialVault.msgOf(e));
      return '';
    }
  }

  private static writeFallback(context: Context, secretB64: string): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(KEY_FALLBACK, secretB64);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'writeFallback failed: %{public}s', CredentialVault.msgOf(e));
    }
  }

  // ── 工具 ──

  private static settle(secret: string, kind: string, note: string): void {
    CredentialVault.cached = secret;
    CredentialVault.kind = kind;
    if (note !== '') {
      CredentialVault.note = note;
    }
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'master password ready kind=%{public}s note=%{public}s',
      kind, CredentialVault.note);
  }

  /**
   * 32 字节 CSPRNG（cryptoFramework.createRandom().generateRandomSync，d.ts:1073/1127）。
   *
   * 随机源不可用（syscap 缺失 / 调用抛错）时**显式失败**，绝不退回弱随机——
   * 可预测的库口令比启动失败危险得多。
   */
  private static randomSecret(): string {
    try {
      if (!canIUse('SystemCapability.Security.CryptoFramework')) {
        throw new Error('SystemCapability.Security.CryptoFramework unavailable');
      }
      const rnd = cryptoFramework.createRandom();
      const blob: cryptoFramework.DataBlob = rnd.generateRandomSync(SECRET_BYTES);
      return new util.Base64Helper().encodeToStringSync(blob.data);
    } catch (e) {
      hilog.error(HILOG_DOMAIN, HILOG_TAG, 'secure random unavailable: %{public}s',
        CredentialVault.msgOf(e));
      throw new JmailError(`安全随机数不可用：${CredentialVault.msgOf(e)}`);
    }
  }

  private static bytes(text: string): Uint8Array {
    return new util.TextEncoder().encodeInto(text);
  }

  /**
   * 本机是否已有持久库文件（dataDir 口径与 EntryAbility/SyncWorkAbility 一致：
   * `${filesDir}/jmail/jmail.db`，见 api.rs:37）。用于区分"首装"与"凭据条目被删"。
   */
  private static dbExists(context: Context): boolean {
    try {
      return fs.accessSync(`${context.filesDir}/jmail/jmail.db`);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'dbExists probe failed: %{public}s',
        CredentialVault.msgOf(e));
      return false;
    }
  }

  private static codeOf(e: Object): number {
    const err = e as BusinessError;
    return typeof err.code === 'number' ? err.code : -1;
  }

  private static msgOf(e: Object): string {
    const err = e as BusinessError;
    const m = err.message;
    return m !== undefined && m !== null && m !== '' ? m : JSON.stringify(e);
  }
}
