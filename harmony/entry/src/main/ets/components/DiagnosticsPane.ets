/**
 * 诊断包（H6 / R-20261211-020）。
 *
 * 背景：审计确认「诊断包缺失」——出问题时只能靠用户口头描述，无法自助取证。
 * 本页展示并可导出一份纯文本诊断摘要，**全部字段均不含凭据/口令/完整邮箱**：
 *   - bundleName / versionName（bundleManager 运行时真值）
 *   - keystoreKind（core 口径：portable-master-password / ephemeral…）
 *   - 凭据来源（H1：asset-store / preferences-fallback，CredentialVault.kindLabel()）
 *   - 设备 ABI + SDK API（deviceInfo.abiList / sdkApiVersion）
 *   - 账户数 / 邮件计数（listThreadsCount 逐账户求和）
 *   - 最近错误（bootError / syncText 摘要）
 *   - 账户清单：邮箱**打码**（a***@domain）
 *
 * 导出通道：FilePickers.saveTextFile（沙箱暂存 → 系统保存器落盘）→ 落 `jmail-diag-<ts>.txt`。
 */

import { hilog } from '@kit.PerformanceAnalysisKit';
import { bundleManager, common } from '@kit.AbilityKit';
import { deviceInfo } from '@kit.BasicServicesKit';

import { JmailRepository } from '../commons/core/JmailRepository';
import { CredentialVault } from '../commons/CredentialVault';
import { AccountDto } from '../commons/core/JmailDtos';
import { saveTextFile } from '../commons/FilePickers';
import { toast } from '../commons/Toast';
import { SubPageHeader } from './SettingsSubPanes';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'DiagnosticsPane';
/** 错误摘要截断长度（避免把整段堆栈塞进诊断包）。 */
const ERROR_SUMMARY_MAX: number = 400;

/** 邮箱打码：`alice@example.com` → `a***@example.com`（保留域名，便于判断服务商）。 */
export function maskEmail(email: string): string {
  const at = email.indexOf('@');
  if (at <= 0) {
    return '***';
  }
  const head = email.substring(0, 1);
  const domain = email.substring(at + 1);
  return `${head}***@${domain}`;
}

/** 时间戳文件名片段（yyyyMMdd-HHmmss，纯数字与连字符，跨文件系统安全）。 */
function stamp(): string {
  const d = new Date();
  const p2 = (n: number): string => n.toString().padStart(2, '0');
  return `${d.getFullYear()}${p2(d.getMonth() + 1)}${p2(d.getDate())}` +
    `-${p2(d.getHours())}${p2(d.getMinutes())}${p2(d.getSeconds())}`;
}

@ComponentV2
export struct DiagnosticsPane {
  @Param onBack: () => void = () => {
  };
  /** 最近启动错误摘要（Index.bootError）。 */
  @Param bootError: string = '';
  /** 最近同步态摘要（Index.syncText）。 */
  @Param syncText: string = '';

  @Local bundleName: string = '-';
  @Local versionName: string = '-';
  @Local keystoreKind: string = '-';
  @Local credentialKind: string = '-';
  @Local credentialNote: string = '';
  @Local abi: string = '-';
  @Local apiVersion: string = '-';
  @Local accountCount: number = 0;
  @Local threadCount: number = 0;
  @Local accounts: AccountDto[] = [];
  @Local pageError: string = '';
  @Local busy: boolean = false;
  @Local exportedPath: string = '';

  aboutToAppear(): void {
    this.loadStatic();
    this.loadCounts();
  }

  /** 静态字段（bundle/设备/凭据来源）：失败逐项留痕，不阻断其余。 */
  private loadStatic(): void {
    try {
      const info = bundleManager.getBundleInfoForSelfSync(
        bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT);
      this.bundleName = info.name !== undefined ? info.name : '-';
      this.versionName = info.versionName;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'bundleInfo failed: %{public}s', (e as Error).message);
      this.pageError = (e as Error).message;
    }
    this.abi = deviceInfo.abiList;
    this.apiVersion = `${deviceInfo.sdkApiVersion}`;
    this.credentialKind = CredentialVault.kindLabel() !== ''
      ? CredentialVault.kindLabel() : '-';
    this.credentialNote = CredentialVault.stateNote();
    this.loadKeystoreKind();
  }

  private async loadKeystoreKind(): Promise<void> {
    try {
      this.keystoreKind = await JmailRepository.keystoreKind();
    } catch (e) {
      this.keystoreKind = `不可用：${(e as Error).message}`;
    }
  }

  /** 账户数 / 邮件计数（逐账户 listThreadsCount 求和；单账户失败留痕不中断）。 */
  private async loadCounts(): Promise<void> {
    try {
      this.accounts = await JmailRepository.listAccounts();
      this.accountCount = this.accounts.length;
    } catch (e) {
      this.accounts = [];
      this.accountCount = 0;
      this.pageError = (e as Error).message;
      return;
    }
    let total = 0;
    for (const a of this.accounts) {
      try {
        total += await JmailRepository.listThreadsCount(a.id, null);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'count account %{public}d failed: %{public}s',
          a.id, (e as Error).message);
      }
    }
    this.threadCount = total;
  }

  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  /** 组装诊断文本（唯一导出口径；邮箱打码、无凭据、无完整地址）。 */
  private buildReport(): string {
    const lines: string[] = [];
    lines.push('Jmail diagnostics');
    lines.push(`generated: ${new Date().toISOString()}`);
    lines.push(`bundleName: ${this.bundleName}`);
    lines.push(`versionName: ${this.versionName}`);
    lines.push(`keystoreKind(core): ${this.keystoreKind}`);
    lines.push(`credentialSource(wrapper): ${this.credentialKind}`);
    if (this.credentialNote !== '') {
      lines.push(`credentialNote: ${this.credentialNote}`);
    }
    lines.push(`abi: ${this.abi}`);
    lines.push(`sdkApiVersion: ${this.apiVersion}`);
    lines.push(`accounts: ${this.accountCount}`);
    lines.push(`threads: ${this.threadCount}`);
    lines.push(`bootError: ${DiagnosticsPane.summarize(this.bootError)}`);
    lines.push(`syncState: ${DiagnosticsPane.summarize(this.syncText)}`);
    lines.push(`pageError: ${DiagnosticsPane.summarize(this.pageError)}`);
    lines.push('accountList:');
    for (const a of this.accounts) {
      // 只出打码邮箱 + 服务商 + 开关态；不出 displayName（可能含真名）
      lines.push(`  - #${a.id} ${maskEmail(a.email)} provider=${a.provider}` +
        ` auth=${a.authType} enabled=${a.isEnabled ? 'true' : 'false'}`);
    }
    return lines.join('\n');
  }

  /** 错误摘要（换行压平 + 截断）。 */
  private static summarize(text: string): string {
    if (text === '') {
      return '-';
    }
    const flat = text.split('\n').join(' ');
    return flat.length > ERROR_SUMMARY_MAX ? `${flat.substring(0, ERROR_SUMMARY_MAX)}…` : flat;
  }

  /** 导出诊断包 → 系统保存器落盘；成功后给出路径，失败原文 toast。 */
  private async exportReport(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.busy = true;
    this.exportedPath = '';
    try {
      const name = `jmail-diag-${stamp()}.txt`;
      const path = await saveTextFile(ctx as common.UIAbilityContext, name, this.buildReport());
      if (path === '') {
        return; // 用户取消：不打扰
      }
      this.exportedPath = path;
      toast(this.resStr($r('app.string.diag_export_done_fmt'), path));
    } catch (e) {
      toast(this.resStr($r('app.string.diag_export_failed_fmt'), (e as Error).message));
    } finally {
      this.busy = false;
    }
  }

  @Builder
  infoRow(label: ResourceStr, value: string) {
    Row({ space: 8 }) {
      Text(label)
        .fontSize(13)
        .fontColor($r('app.color.c_text_secondary'))
        .constraintSize({ minWidth: 132 })
      Text(value)
        .fontSize(13)
        .fontColor($r('app.color.c_text'))
        .layoutWeight(1)
        .maxLines(3)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
    }
    .width('100%')
    .padding({
      left: $r('app.float.mobile_gutter_edge'),
      right: $r('app.float.mobile_gutter_edge'),
      top: 8,
      bottom: 8
    })
    .backgroundColor($r('app.color.c_surface'))
    .alignItems(VerticalAlign.Top)
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.diag_title'), onBack: () => this.onBack() })

      Scroll() {
        Column({ space: 1 }) {
          this.infoRow($r('app.string.diag_bundle'), this.bundleName)
          this.infoRow($r('app.string.diag_version'), this.versionName)
          this.infoRow($r('app.string.diag_keystore'), this.keystoreKind)
          this.infoRow($r('app.string.diag_credential'), this.credentialKind)
          if (this.credentialNote !== '') {
            this.infoRow($r('app.string.diag_credential_note'), this.credentialNote)
          }
          this.infoRow($r('app.string.diag_device'), `${this.abi} · API ${this.apiVersion}`)
          this.infoRow($r('app.string.diag_accounts'),
            `${this.accountCount} · ${this.resStr($r('app.string.diag_threads_fmt'), `${this.threadCount}`)}`)
          this.infoRow($r('app.string.diag_boot_error'),
            DiagnosticsPane.summarize(this.bootError))
          this.infoRow($r('app.string.diag_sync_state'),
            DiagnosticsPane.summarize(this.syncText))

          // 账户清单（打码展示，与导出内容同源）
          if (this.accounts.length > 0) {
            Text($r('app.string.diag_account_list'))
              .fontSize(13)
              .fontColor($r('app.color.c_text_secondary'))
              .width('100%')
              .padding({
                left: $r('app.float.mobile_gutter_edge'),
                right: $r('app.float.mobile_gutter_edge'),
                top: 12,
                bottom: 4
              })
            ForEach(this.accounts, (a: AccountDto) => {
              Text(`#${a.id} · ${maskEmail(a.email)} · ${a.provider}`)
                .fontSize(13)
                .fontColor($r('app.color.c_text'))
                .width('100%')
                .padding({
                  left: $r('app.float.mobile_gutter_edge'),
                  right: $r('app.float.mobile_gutter_edge'),
                  top: 6,
                  bottom: 6
                })
                .backgroundColor($r('app.color.c_surface'))
            }, (a: AccountDto) => `diag-acc-${a.id}`)
          }

          Text($r('app.string.diag_privacy_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 12,
              bottom: 8
            })

          Button($r('app.string.diag_export'))
            .width('100%')
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor($r('app.color.c_on_brand'))
            .fontSize(15)
            .enabled(!this.busy)
            .onClick(() => {
              this.exportReport();
            })

          if (this.exportedPath !== '') {
            Text(this.resStr($r('app.string.diag_export_done_fmt'), this.exportedPath))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .width('100%')
              .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), top: 8 })
          }
          if (this.pageError !== '') {
            Text(this.pageError)
              .fontSize(12)
              .fontColor($r('app.color.c_danger'))
              .width('100%')
              .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), top: 8 })
          }
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding({ bottom: 24 })
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}
