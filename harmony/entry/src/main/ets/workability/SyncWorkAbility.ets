/**
 * 周期兜底收信（M3-W4：docs/06 §5.1 三层调度第 ② 层）。
 *
 * 系统按 WorkInfo（isRepeat + isPersisted + ANY 网络）拉起本扩展，跑一次增量同步；
 * 有新邮件时发一条聚合通知（尊重通知偏好：总开关/免打扰/锁屏隐藏/账户静音）。
 *
 * 注意：
 *   - 本扩展运行在独立进程上下文，JmailRepository 的静态单例与主进程不共享，
 *     因此这里首次进入必须先 init（幂等单飞，dataDir 与主进程同路径）。
 *   - 扩展里没有 UIContext，资源文案用自身 context.resourceManager 解析。
 *   - onWorkStart 内异步工作必须自行 catch（扩展生命周期只保证一段有界时间）。
 */

import { WorkSchedulerExtensionAbility, workScheduler } from '@kit.BackgroundTasksKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

import { JmailRepository } from '../commons/core/JmailRepository';
import { CredentialVault } from '../commons/CredentialVault';
import { AccountDto, ThreadDto } from '../commons/core/JmailDtos';
import { NotifyPrefs, NotifySettings } from '../commons/NotifyPrefs';
import { Notifier } from '../commons/Notifier';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'SyncWorkAbility';

export default class SyncWorkAbility extends WorkSchedulerExtensionAbility {
  onWorkStart(work: workScheduler.WorkInfo): void {
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'onWorkStart workId=%{public}d', work.workId);
    this.runOnce().catch((e: Error) => {
      hilog.error(HILOG_DOMAIN, HILOG_TAG, 'runOnce failed: %{public}s', e.message);
    });
  }

  onWorkStop(work: workScheduler.WorkInfo): void {
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'onWorkStop workId=%{public}d', work.workId);
  }

  /** 跑一次全账户增量同步（无 UI；失败只留痕，不重试——下个周期会再来）。 */
  private async runOnce(): Promise<void> {
    const dataDir = `${this.context.filesDir}/jmail`;
    if (!JmailRepository.isInitialized()) {
      // 独立进程也必须取同一把主密码（H1）：否则本进程用内存档初始化 →
      // 打不开主进程写入的持久库（或读到空库），后台收信形同失效。
      const pw = await CredentialVault.ensure(this.context);
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'master password kind=%{public}s',
        CredentialVault.kindLabel());
      await JmailRepository.init(dataDir, pw);
    }
    const settings: NotifySettings = NotifyPrefs.readSync(this.context);
    const accounts: AccountDto[] = await JmailRepository.listAccounts();
    for (let i = 0; i < accounts.length; i++) {
      const a = accounts[i];
      try {
        const report = await JmailRepository.syncAccount(a.id, (): void => {
          // 扩展内无进度 UI：忽略进度事件
        });
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'account %{public}d pulled=%{public}d',
          a.id, report.pulledNew);
        if (report.pulledNew > 0) {
          await this.notifyNewMail(a, settings, report.pulledNew);
        }
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'sync account %{public}d failed: %{public}s',
          a.id, (e as Error).message);
      }
    }
  }

  /** 新邮件通知（规则与前台一致：总开关 / 静音账户 / 免打扰 / 锁屏隐藏）。 */
  private async notifyNewMail(a: AccountDto, settings: NotifySettings,
    count: number): Promise<void> {
    if (!settings.newMailEnabled || settings.mutedAccounts.indexOf(a.id) >= 0) {
      return;
    }
    if (NotifyPrefs.isInDnd(settings, new Date())) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'dnd active, skip notify');
      return;
    }
    let subject = '';
    let threadId = -1;
    try {
      const rows: ThreadDto[] = await JmailRepository.listThreads(a.id, null, 0, 1);
      if (rows.length > 0) {
        subject = rows[0].subject ?? this.str($r('app.string.read_no_subject'));
        threadId = rows[0].threadId;
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'listThreads failed: %{public}s', (e as Error).message);
    }
    const label = a.displayName !== null && a.displayName !== '' ? a.displayName : a.email;
    const title = this.strFmt($r('app.string.notify_new_mail_title_fmt'), `${count}`);
    // H5 / R-20261111-011：通知 id 按会话（threadId）折叠，同账户多会话并存不再互相覆盖
    await Notifier.publishNewMail(threadId, label, subject, settings.lockScreenHide,
      title, this.str($r('app.string.notify_new_mail_hidden')));
  }

  /** 资源文案解析（扩展上下文，无 UIContext）。 */
  private str(res: Resource): string {
    try {
      return this.context.resourceManager.getStringSync(res.id);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getStringSync failed: %{public}s', JSON.stringify(e));
      return '';
    }
  }

  /** 带 %1$s 占位符的资源文案。 */
  private strFmt(res: Resource, ...args: string[]): string {
    try {
      return this.context.resourceManager.getStringSync(res.id, ...args);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getStringSync(fmt) failed: %{public}s', JSON.stringify(e));
      return '';
    }
  }
}
