/**
 * 账户向导页（M3 W1~W2 内测；docs/10 §5.8 首启流 D7/D8 的 compact 全屏推栈形态）。
 * 流：表单（QQ/163 授权码预设 | 其他 IMAP 手填）→ testConnection（IMAP/SMTP 分探结果展示）
 * → addAccount → syncAccount（进度实时经 threadsafe function 芯片）→ 完成回调。
 * 表单页恒 L3 全屏（docs/10 §6 判定：文本输入+多步骤）。
 * token 全核销（$r 资源，零魔法色值；品牌区外零新色值红线）。
 */

import { JmailRepository } from '../commons/core/JmailRepository';
import { AccountConfigInput, ConnectionTestDto } from '../commons/core/JmailDtos';

/** 快捷预设（公开服务商内置预设——Foxmail/Outlook 同类惯例，公开协议端口；无任何凭据。私有服务器走手填）。 */
class PresetItem {
  label: string = '';
  imapHost: string = '';
  imapPort: number = 993;
  smtpHost: string = '';
  smtpPort: number = 465;

  constructor(label: string, imapHost: string, imapPort: number, smtpHost: string, smtpPort: number) {
    this.label = label;
    this.imapHost = imapHost;
    this.imapPort = imapPort;
    this.smtpHost = smtpHost;
    this.smtpPort = smtpPort;
  }
}

const PRESETS: PresetItem[] = [
  new PresetItem('QQ 邮箱', 'imap.qq.com', 993, 'smtp.qq.com', 465),
  new PresetItem('163 邮箱', 'imap.163.com', 993, 'smtp.163.com', 465),
  new PresetItem('其他 IMAP', '', 993, '', 465)
];

const LABEL_SIZE: number = 13;

@ComponentV2
export struct AccountWizardPane {
  /** 完成回调（账户已入库 + 首同步完成/跳过）→ 宿主刷新账户列表。 */
  @Param onFinished: () => void = () => {
  };
  @Local presetIdx: number = 0;
  @Local email: string = '';
  @Local secret: string = '';
  @Local imapHost: string = '';
  @Local imapPort: string = '993';
  @Local smtpHost: string = '';
  @Local smtpPort: string = '465';
  @Local testing: boolean = false;
  @Local testResult: string = '';
  @Local testOk: boolean = false;
  @Local adding: boolean = false;
  @Local syncProgress: string = '';
  @Local errorText: string = '';

  private applyPreset(idx: number): void {
    this.presetIdx = idx;
    const p = PRESETS[idx];
    this.imapHost = p.imapHost;
    this.imapPort = p.imapPort.toString();
    this.smtpHost = p.smtpHost;
    this.smtpPort = p.smtpPort.toString();
    this.testResult = '';
    this.testOk = false;
  }

  private buildConfig(): AccountConfigInput {
    return {
      provider: 'imap',
      authType: 'app_password',
      email: this.email,
      displayName: undefined,
      color: undefined,
      imapHost: this.imapHost,
      imapPort: Number(this.imapPort),
      imapSecurity: 'tls',
      smtpHost: this.smtpHost,
      smtpPort: Number(this.smtpPort),
      smtpSecurity: 'tls',
      syncWindowDays: 30
    } as AccountConfigInput;
  }

  private inputValid(): boolean {
    return this.email.includes('@') && this.secret.length > 0 && this.imapHost.length > 0
      && this.smtpHost.length > 0 && !isNaN(Number(this.imapPort)) && !isNaN(Number(this.smtpPort));
  }

  private async runTest(): Promise<void> {
    this.testing = true;
    this.errorText = '';
    this.testResult = '';
    try {
      const r: ConnectionTestDto = await JmailRepository.testConnection(this.buildConfig(), this.secret);
      this.testOk = r.imapOk && r.smtpOk;
      this.testResult = `IMAP ${r.imapOk ? '✓' : '✗'}：${r.imapDetail}；SMTP ${r.smtpOk ? '✓' : '✗'}：${r.smtpDetail}`;
    } catch (e) {
      this.testOk = false;
      this.errorText = (e as Error).message;
    }
    this.testing = false;
  }

  private async runAddAndSync(): Promise<void> {
    this.adding = true;
    this.errorText = '';
    this.syncProgress = '';
    try {
      const accountId = await JmailRepository.addAccount(this.buildConfig(), this.secret);
      this.syncProgress = '首同步中…';
      const report = await JmailRepository.syncAccount(accountId, (ev): void => {
        this.syncProgress = `${ev.kind} ${ev.folder ?? ''} ${ev.detail}`;
      });
      this.syncProgress = `完成：新邮件 ${report.pulledNew} · 标志 ${report.flagsUpdated}`;
      this.adding = false;
      this.onFinished();
    } catch (e) {
      this.errorText = (e as Error).message;
      this.adding = false;
    }
  }

  @Builder
  fieldRow(label: string, placeholder: string, bound: string, isNumber: boolean) {
    Row({ space: 10 }) {
      Text(label)
        .fontSize(LABEL_SIZE)
        .width(76)
        .fontColor($r('app.color.c_text'))
      TextInput({ text: bound, placeholder: placeholder })
        .fontSize(14)
        .height($r('app.float.mobile_touch_target_min'))
        .layoutWeight(1)
        .backgroundColor($r('app.color.c_surface_alt'))
        .borderRadius(10)
        .type(isNumber ? InputType.NUMBER_DECIMAL : InputType.Normal)
        .onChange((v: string) => {
          if (label === '邮箱') {
            this.email = v;
          } else if (label === '授权码') {
            this.secret = v;
          } else if (label === 'IMAP 主机') {
            this.imapHost = v;
          } else if (label === 'IMAP 端口') {
            this.imapPort = v;
          } else if (label === 'SMTP 主机') {
            this.smtpHost = v;
          } else if (label === 'SMTP 端口') {
            this.smtpPort = v;
          }
        })
    }
    .width('100%')
  }

  build() {
    Column() {
      // 顶栏 56vp
      Row({ space: 4 }) {
        Text($r('app.string.wizard_title'))
          .fontSize(16)
          .fontWeight(600)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
      }
      .width('100%')
      .height($r('app.float.mobile_top_bar_height'))
      .padding({ left: 16, right: 16 })
      .backgroundColor($r('app.color.c_surface'))

      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)

      Scroll() {
        Column({ space: 12 }) {
          // 快捷预设 chips
          Row({ space: 8 }) {
            ForEach(PRESETS, (p: PresetItem, idx: number) => {
              Text(p.label)
                .fontSize(13)
                .fontColor(this.presetIdx === idx ? Color.White : $r('app.color.c_text'))
                .backgroundColor(this.presetIdx === idx ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
                .borderRadius(14)
                .height(28)
                .padding({ left: 12, right: 12 })
                .onClick(() => this.applyPreset(idx))
            }, (p: PresetItem) => p.label)
          }
          .width('100%')

          this.fieldRow('邮箱', 'user@example.com', this.email, false)
          this.fieldRow('授权码', '服务端生成的授权码', this.secret, false)
          this.fieldRow('IMAP 主机', 'imap.example.com', this.imapHost, false)
          this.fieldRow('IMAP 端口', '993', this.imapPort, true)
          this.fieldRow('SMTP 主机', 'smtp.example.com', this.smtpHost, false)
          this.fieldRow('SMTP 端口', '465', this.smtpPort, true)

          Text($r('app.string.wizard_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')

          if (this.testResult !== '') {
            Text(this.testResult)
              .fontSize(12)
              .fontColor(this.testOk ? $r('app.color.c_success') : $r('app.color.c_danger'))
              .width('100%')
          }
          if (this.errorText !== '') {
            Text(this.errorText)
              .fontSize(12)
              .fontColor($r('app.color.c_danger'))
              .width('100%')
          }
          if (this.syncProgress !== '') {
            Text(this.syncProgress)
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .width('100%')
          }

          // 分探按钮
          Button($r('app.string.wizard_test'))
            .width('100%')
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_surface_alt'))
            .fontColor($r('app.color.c_text'))
            .enabled(this.inputValid() && !this.testing && !this.adding)
            .onClick(() => {
              this.runTest();
            })

          // 入库 + 首同步
          Button($r('app.string.wizard_add_sync'))
            .width('100%')
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor(Color.White)
            .enabled(this.inputValid() && this.testOk && !this.adding)
            .onClick(() => {
              this.runAddAndSync();
            })
        }
        .alignItems(HorizontalAlign.Start)
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 16,
          bottom: 24
        })
        .width('100%')
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)
      .backgroundColor($r('app.color.c_bg'))
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
  }
}
