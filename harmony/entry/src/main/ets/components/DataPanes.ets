/**
 * 数据类设置页（M3-W4）：标签管理 + 数据与备份。
 *
 * LabelsPane：listLabels / createLabel / deleteLabel（按账户，真数据 + 失败原文上浮）。
 * BackupPane：
 *   - 备份：picker 选目录 → backup(dir)（core 生成 zip），展示返回路径与字节数；
 *   - 恢复：picker 选 zip → 二次确认（会覆盖当前数据）→ restore(path)，展示回执；
 *     rolledBack=true 时明确显示「已回滚」而不是谎报成功；
 *   - 导出 MBOX：picker 选目录 → exportMbox(folderId, path) → 展示条数；
 *   - 导出 EML：picker 选目录 → exportEml(messageIds, dir) → 展示写出文件数。
 *
 * 权限：全部走系统文件选择器（DocumentViewPicker），用户手动选取即授权，无需存储权限。
 */

import { common } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

import { JmailRepository } from '../commons/core/JmailRepository';
import { AccountDto, LabelDto, RestoreReportDto } from '../commons/core/JmailDtos';
import { baseName, clearTempDir, fileSize, pickExistingFile, saveDirContentsAs, saveFileAs,
  tempExportDir } from '../commons/FilePickers';
import { formatBytes } from './ReadPanes';
import { toast } from '../commons/Toast';
import { SubPageHeader } from './SettingsSubPanes';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'DataPanes';
/** 导出/备份文件名前缀（时间戳后缀由 core 生成，这里只给名字提示）。 */
const BACKUP_NAME_HINT: string = 'jmail-backup.zip';

@ComponentV2
export struct LabelsPane {
  @Param onBack: () => void = () => {
  };
  @Local accounts: AccountDto[] = [];
  @Local accountId: number = -1;
  @Local labels: LabelDto[] = [];
  @Local newName: string = '';
  @Local loading: boolean = false;
  @Local errorText: string = '';
  @Local busy: boolean = false;

  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      hilog.warn(HILOG_DOMAIN, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  aboutToAppear(): void {
    this.loadAccounts();
  }

  private async loadAccounts(): Promise<void> {
    try {
      this.accounts = await JmailRepository.listAccounts();
      if (this.accounts.length > 0) {
        this.accountId = this.accounts[0].id;
        await this.loadLabels();
      }
    } catch (e) {
      this.errorText = (e as Error).message;
    }
  }

  private async loadLabels(): Promise<void> {
    if (this.accountId < 0) {
      return;
    }
    this.loading = true;
    this.errorText = '';
    try {
      this.labels = await JmailRepository.listLabels(this.accountId);
    } catch (e) {
      this.labels = [];
      this.errorText = (e as Error).message;
    }
    this.loading = false;
  }

  private async doCreate(): Promise<void> {
    const name = this.newName.trim();
    if (name === '' || this.accountId < 0) {
      return;
    }
    this.busy = true;
    try {
      await JmailRepository.createLabel(this.accountId, name);
      this.newName = '';
      await this.loadLabels();
    } catch (e) {
      this.errorText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    this.busy = false;
  }

  private async remove(label: LabelDto): Promise<void> {
    this.busy = true;
    try {
      await JmailRepository.deleteLabel(label.id);
      await this.loadLabels();
    } catch (e) {
      this.errorText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    this.busy = false;
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.labels_title'), onBack: () => this.onBack() })

      if (this.accounts.length === 0) {
        Text($r('app.string.empty_no_account'))
          .fontSize(14)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
          .textAlign(TextAlign.Center)
          .layoutWeight(1)
      } else {
        if (this.accounts.length > 1) {
          Row({ space: 8 }) {
            ForEach(this.accounts, (a: AccountDto) => {
              Text(a.displayName !== null && a.displayName !== '' ? a.displayName : a.email)
                .fontSize(13)
                .maxLines(1)
                .fontColor(this.accountId === a.id ? $r('app.color.c_on_brand') : $r('app.color.c_text'))
                .backgroundColor(this.accountId === a.id ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_pill'))
                .height($r('app.float.mobile_touch_target_min'))
                .padding({ left: 14, right: 14 })
                .textAlign(TextAlign.Center)
                .onClick(() => {
                  this.accountId = a.id;
                  this.loadLabels();
                })
            }, (a: AccountDto) => `lab-acc-${a.id}`)
          }
          .width('100%')
          .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), top: 8 })
        }

        // 新建标签
        Row({ space: 8 }) {
          TextInput({ text: this.newName, placeholder: $r('app.string.label_new_hint') })
            .fontSize(14)
            .height($r('app.float.mobile_touch_target_min'))
            .layoutWeight(1)
            .backgroundColor($r('app.color.c_surface_alt'))
            .borderRadius($r('app.float.r_lg'))
            .onChange((v: string) => {
              this.newName = v;
            })
          Button($r('app.string.common_add'))
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor($r('app.color.c_on_brand'))
            .fontSize(14)
            .enabled(!this.busy && this.newName.trim().length > 0)
            .onClick(() => {
              this.doCreate();
            })
        }
        .width('100%')
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 8,
          bottom: 8
        })

        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)

        if (this.loading) {
          LoadingProgress()
            .width(28)
            .height(28)
            .color($r('app.color.c_primary'))
            .margin({ top: 32 })
        } else if (this.labels.length === 0) {
          Text($r('app.string.labels_empty'))
            .fontSize(14)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .textAlign(TextAlign.Center)
            .margin({ top: 32 })
        } else {
          List({ space: 0 }) {
            ForEach(this.labels, (l: LabelDto) => {
              ListItem() {
                Row({ space: 8 }) {
                  Text(l.name)
                    .fontSize(14)
                    .fontColor($r('app.color.c_text'))
                    .layoutWeight(1)
                    .maxLines(1)
                    .textOverflow({ overflow: TextOverflow.Ellipsis })
                  Text($r('app.string.common_delete'))
                    .fontSize(13)
                    .fontColor($r('app.color.c_danger'))
                    .height($r('app.float.mobile_touch_target_min'))
                    .padding({ left: 8, right: 8 })
                    .textAlign(TextAlign.Center)
                    .onClick(() => {
                      this.remove(l);
                    })
                }
                .width('100%')
                .height($r('app.float.mobile_setting_row_height'))
                .padding({ left: $r('app.float.mobile_gutter_edge'), right: 12 })
                .backgroundColor($r('app.color.c_surface'))
              }
            }, (l: LabelDto) => `label-${l.id}`)
          }
          .width('100%')
          .layoutWeight(1)
          .divider({ strokeWidth: 1, color: $r('app.color.c_border'), startMargin: 24 })
        }

        if (this.errorText !== '') {
          Text(this.errorText)
            .fontSize(12)
            .fontColor($r('app.color.c_danger'))
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), top: 8 })
        }
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}

@ComponentV2
export struct BackupPane {
  @Param onBack: () => void = () => {
  };
  /** 当前文件夹（导出 MBOX 目标）。 */
  @Param folderId: number = -1;
  @Param folderName: string = '';
  /** 当前会话的消息 id（导出 EML 目标）。 */
  @Param messageIds: number[] = [];
  /** 恢复成功后通知宿主重载账户/文件夹/列表（数据已整体换血）。 */
  @Param onRestored: () => void = () => {
  };

  @Local busy: boolean = false;
  @Local statusText: string = '';
  @Local errorText: string = '';
  @Local confirmRestore: boolean = false;
  @Local pendingZip: string = '';

  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      hilog.warn(HILOG_DOMAIN, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  private hostContext(): common.UIAbilityContext | null {
    const ctx = this.getUIContext().getHostContext();
    return ctx === undefined ? null : ctx as common.UIAbilityContext;
  }

  /** 备份：沙箱暂存 → core 生成 zip → 按用户选定文件名写出（不再丢名字/留 0 字节）。 */
  private async doBackup(): Promise<void> {
    const ctx = this.hostContext();
    if (ctx === null) {
      return;
    }
    this.busy = true;
    this.errorText = '';
    this.statusText = '';
    let saved = '';
    try {
      const temp = tempExportDir(ctx);
      clearTempDir(temp);
      const produced = await JmailRepository.backup(temp);
      saved = await saveFileAs(ctx, BACKUP_NAME_HINT, produced);
      if (saved === '') {
        return; // 用户取消：finally 复位 busy
      }
      this.statusText = this.resStr($r('app.string.backup_done_fmt'), saved, formatBytes(fileSize(saved)));
    } catch (e) {
      this.errorText = (e as Error).message;
    } finally {
      this.busy = false;
    }
  }

  /** 恢复第一步：选 zip → 二次确认。 */
  private async chooseRestore(): Promise<void> {
    const ctx = this.hostContext();
    if (ctx === null) {
      return;
    }
    this.busy = true;
    this.errorText = '';
    try {
      const zip = await pickExistingFile(ctx, '.zip');
      if (zip === '') {
        return;
      }
      this.pendingZip = zip;
      this.confirmRestore = true;
    } catch (e) {
      this.errorText = (e as Error).message;
    } finally {
      this.busy = false;
    }
  }

  /** 恢复第二步：确认后调用 core（失败会回滚，报告里明确显示）；成功后通知宿主刷新。 */
  private async doRestore(): Promise<void> {
    this.confirmRestore = false;
    this.busy = true;
    this.errorText = '';
    this.statusText = '';
    try {
      const report: RestoreReportDto = await JmailRepository.restore(this.pendingZip);
      if (report.rolledBack) {
        this.errorText = this.resStr($r('app.string.restore_rolled_back'));
      } else {
        this.statusText = this.resStr($r('app.string.restore_done_fmt'),
          `${report.messages}`, `${report.blobsRestored}`);
        // 恢复后数据整体换血：通知宿主重载账户/文件夹/列表（否则界面仍是旧库投影）
        this.onRestored();
      }
    } catch (e) {
      this.errorText = (e as Error).message;
    } finally {
      this.busy = false;
    }
  }

  /** 导出当前文件夹为 MBOX（沙箱写 → 按用户选定文件名写出）。 */
  private async doExportMbox(): Promise<void> {
    const ctx = this.hostContext();
    if (ctx === null) {
      return;
    }
    if (this.folderId < 0) {
      this.errorText = this.resStr($r('app.string.export_need_folder'));
      return;
    }
    this.busy = true;
    this.errorText = '';
    this.statusText = '';
    try {
      const temp = tempExportDir(ctx);
      clearTempDir(temp);
      const tempPath = `${temp}/jmail.mbox`;
      const count = await JmailRepository.exportMbox(this.folderId, tempPath);
      const saved = await saveFileAs(ctx, 'jmail.mbox', tempPath);
      if (saved === '') {
        return;
      }
      this.statusText = this.resStr($r('app.string.export_mbox_done_fmt'), saved, `${count}`);
    } catch (e) {
      this.errorText = (e as Error).message;
    } finally {
      this.busy = false;
    }
  }

  /** 导出当前会话为 EML（沙箱多文件 → 复制到用户选定目录）。 */
  private async doExportEml(): Promise<void> {
    const ctx = this.hostContext();
    if (ctx === null) {
      return;
    }
    if (this.messageIds.length === 0) {
      this.errorText = this.resStr($r('app.string.export_need_thread'));
      return;
    }
    this.busy = true;
    this.errorText = '';
    this.statusText = '';
    try {
      const temp = tempExportDir(ctx);
      clearTempDir(temp);
      await JmailRepository.exportEml(this.messageIds, temp);
      const copied = await saveDirContentsAs(ctx, 'jmail.eml', temp);
      if (copied === 0) {
        return;
      }
      this.statusText = this.resStr($r('app.string.export_eml_done_fmt'), `${copied}`,
        this.resStr($r('app.string.export_eml_dest_note')));
    } catch (e) {
      this.errorText = (e as Error).message;
    } finally {
      this.busy = false;
    }
  }

  /** action 分发（@Builder 不收函数参数）。 */
  private onAction(action: string): void {
    if (action === 'backup') {
      this.doBackup();
      return;
    }
    if (action === 'restore') {
      this.chooseRestore();
      return;
    }
    if (action === 'mbox') {
      this.doExportMbox();
      return;
    }
    if (action === 'eml') {
      this.doExportEml();
    }
  }

  @Builder
  actionRow(label: ResourceStr, hint: ResourceStr, action: string) {
    Column({ space: 2 }) {
      Row({ space: 8 }) {
        Text(label)
          .fontSize(14)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
        Text('›')
          .fontSize(16)
          .fontColor($r('app.color.c_text_secondary'))
      }
      .width('100%')
      if (hint !== '') {
        Text(hint)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
      }
    }
    .width('100%')
    .padding({
      left: $r('app.float.mobile_gutter_edge'),
      right: $r('app.float.mobile_gutter_edge'),
      top: 8,
      bottom: 8
    })
    .backgroundColor($r('app.color.c_surface'))
    .onClick(() => this.onAction(action))
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.backup_title'), onBack: () => this.onBack() })

      Scroll() {
        Column({ space: 2 }) {
          Text($r('app.string.backup_group_backup'))
            .fontSize(13)
            .fontWeight(600)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), top: 14, bottom: 6 })
          this.actionRow($r('app.string.backup_do'), $r('app.string.backup_hint'), 'backup')

          Text($r('app.string.restore_group'))
            .fontSize(13)
            .fontWeight(600)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), top: 14, bottom: 6 })
          this.actionRow($r('app.string.restore_do'), $r('app.string.restore_hint'), 'restore')
          if (this.confirmRestore) {
            Column({ space: 8 }) {
              Text(this.resStr($r('app.string.restore_confirm_fmt'), baseName(this.pendingZip)))
                .fontSize(12)
                .fontColor($r('app.color.c_text'))
                .width('100%')
              Row({ space: 8 }) {
                Button($r('app.string.common_cancel'))
                  .height($r('app.float.mobile_touch_target_min'))
                  .backgroundColor($r('app.color.c_surface_alt'))
                  .fontColor($r('app.color.c_text'))
                  .fontSize(14)
                  .layoutWeight(1)
                  .onClick(() => {
                    this.confirmRestore = false;
                  })
                Button($r('app.string.restore_do'))
                  .height($r('app.float.mobile_touch_target_min'))
                  .backgroundColor($r('app.color.c_danger'))
                  .fontColor($r('app.color.c_on_brand'))
                  .fontSize(14)
                  .layoutWeight(1)
                  .onClick(() => {
                    this.doRestore();
                  })
              }
              .width('100%')
            }
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 8,
              bottom: 8
            })
            .backgroundColor($r('app.color.c_surface_alt'))
          }

          Text($r('app.string.export_group'))
            .fontSize(13)
            .fontWeight(600)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), top: 14, bottom: 6 })
          this.actionRow($r('app.string.export_mbox'),
            this.folderName !== '' ? this.folderName : $r('app.string.export_need_folder'), 'mbox')
          this.actionRow($r('app.string.export_eml'),
            `${this.messageIds.length}`, 'eml')

          if (this.busy) {
            Row({ space: 6 }) {
              LoadingProgress()
                .width(16)
                .height(16)
                .color($r('app.color.c_primary'))
              Text($r('app.string.common_loading'))
                .fontSize(12)
                .fontColor($r('app.color.c_text_secondary'))
            }
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), top: 10 })
          }

          if (this.statusText !== '') {
            Text(this.statusText)
              .fontSize(12)
              .fontColor($r('app.color.c_success'))
              .width('100%')
              .padding({
                left: $r('app.float.mobile_gutter_edge'),
                right: $r('app.float.mobile_gutter_edge'),
                top: 10
              })
          }
          if (this.errorText !== '') {
            Text(this.errorText)
              .fontSize(12)
              .fontColor($r('app.color.c_danger'))
              .width('100%')
              .padding({
                left: $r('app.float.mobile_gutter_edge'),
                right: $r('app.float.mobile_gutter_edge'),
                top: 10
              })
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
