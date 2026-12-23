/**
 * 账户向导页（M3 W1~W2 内测；docs/10 §5.8 首启流 compact 全屏推栈形态）。
 * 流：表单（QQ/163 授权码预设 | 其他 IMAP 手填）→ testConnection（IMAP/SMTP 分探结果展示）
 * → addAccount → syncAccount（进度实时经 threadsafe function 芯片）→ 完成回调。
 * 表单页恒 L3 全屏（docs/10 §6 判定：文本输入+多步骤）。
 * token 全核销（$r 资源，零魔法色值；品牌区外零新色值红线）。
 * i18n（终审 P1 必改）：全部文案走 string.json 四语（术语对齐 Android wizard_* 同语义键）；
 * 字段路由按 field 键名（绝不能按 label 文案路由——国际化即断，评审已点名）。
 */

import { hilog } from '@kit.PerformanceAnalysisKit';
import { JmailRepository } from '../commons/core/JmailRepository';
import { AccountConfigInput, ConnectionTestDto } from '../commons/core/JmailDtos';
import { wizardProgress } from '../commons/WizardProgress';
import { OptionChip } from './SettingsSubPanes';

/** 快捷预设（公开服务商内置预设——Foxmail/Outlook 同类惯例，公开协议端口；无任何凭据。私有服务器走手填）。
 *  id 为稳定 ForEach key；label 为四语资源。 */
class PresetItem {
  id: string = '';
  label: ResourceStr = '';
  imapHost: string = '';
  imapPort: number = 993;
  smtpHost: string = '';
  smtpPort: number = 465;

  constructor(id: string, label: ResourceStr, imapHost: string, imapPort: number, smtpHost: string, smtpPort: number) {
    this.id = id;
    this.label = label;
    this.imapHost = imapHost;
    this.imapPort = imapPort;
    this.smtpHost = smtpHost;
    this.smtpPort = smtpPort;
  }
}

const PRESETS: PresetItem[] = [
  new PresetItem('qq', $r('app.string.wizard_preset_qq'), 'imap.qq.com', 993, 'smtp.qq.com', 465),
  new PresetItem('163', $r('app.string.wizard_preset_163'), 'imap.163.com', 993, 'smtp.163.com', 465),
  new PresetItem('other', $r('app.string.wizard_preset_other'), '', 993, '', 465)
];

const LABEL_SIZE: number = 13;
const LABEL_MIN_WIDTH: number = 76; // 短标签对齐下限；长标签（EN/韩）弹性加宽，单行不折行

/** 字段路由键名（onChange 按 key 归位——label 文案随语言变化，绝不可作为路由依据）。 */
const FIELD_EMAIL: string = 'email';
const FIELD_SECRET: string = 'secret';
const FIELD_IMAP_HOST: string = 'imapHost';
const FIELD_IMAP_PORT: string = 'imapPort';
const FIELD_SMTP_HOST: string = 'smtpHost';
const FIELD_SMTP_PORT: string = 'smtpPort';

/** 认证方式取值（与 core `AuthType` 的 JSON 字面量一致：`app_password` / `oauth2`）。
 *  此前恒写死 `app_password`（审计 B 档 `AccountWizardPane.ets:105`），core/NAPI 侧的
 *  `oauth2` 分支因此永远接不到——本页改成随用户选择变化。 */
const AUTH_APP_PASSWORD: string = 'app_password';
const AUTH_OAUTH2: string = 'oauth2';
/** Radio 分组名（同组才能互斥；固定字面量，不随语言变化）。 */
const AUTH_RADIO_GROUP: string = 'wizardAuthType';

/** R-20261223-004：加密方式取值（与 core `Security::from_db` JSON 字面量一致：tls/none）。
 *  两态起步：SSL/TLS（默认，不改变现行为）/ 无加密明文（明文 mock/自建服务器，D-16 用户显式开启）。
 *  Windows AccountWizard.tsx 与门面（jmail-core-ohos dto.rs security_from）同语义对齐。 */
const SEC_TLS: string = 'tls';
const SEC_NONE: string = 'none';
/** 明文档端口 hint 建议值（IMAP 143 / SMTP 25；SSL/TLS 档维持 993/465）。 */
const PORT_HINT_TLS: string = '993';
const PORT_HINT_SMTP_TLS: string = '465';
const PORT_HINT_NONE_IMAP: string = '143';
const PORT_HINT_NONE_SMTP: string = '25';

@ComponentV2
export struct AccountWizardPane {
  /** 完成回调（账户已入库 + 首同步完成/跳过）→ 宿主刷新账户列表。 */
  @Param onFinished: () => void = () => {
  };
  /** 返回回调（左上 ← / 放弃填写确认后）→ 宿主 pop 本页。 */
  @Param onBack: () => void = () => {
  };
  /** 放弃填写二次确认（M3-W3：全屏推栈页此前无返回按钮，填一半无可见出口）。 */
  @Local confirmDiscard: boolean = false;
  @Local presetIdx: number = 0;
  /** 认证方式（应用专用密码 / OAuth2）：决定 buildConfig().authType，并决定密码框是否出现。 */
  @Local authType: string = AUTH_APP_PASSWORD;
  @Local email: string = '';
  @Local secret: string = '';
  @Local imapHost: string = '';
  @Local imapPort: string = '993';
  @Local smtpHost: string = '';
  @Local smtpPort: string = '465';
  /** R-20261223-004：加密方式（IMAP/SMTP 各自独立选择；默认 SSL/TLS 不改变现行为）。 */
  @Local imapSecurity: string = SEC_TLS;
  @Local smtpSecurity: string = SEC_TLS;
  @Local testing: boolean = false;
  @Local testResult: string = '';
  @Local testOk: boolean = false;
  @Local adding: boolean = false;
  @Local syncProgress: string = '';
  @Local errorText: string = '';
  /** R-20261221-001：首同步阶段反馈——阶段事件复用既有 SyncEvent 流（core Started/
   *  FolderSynced/MessageFetched/Cancelled 经 JmailRepository.syncAccount 进度回调投递），
   *  取消复用既有 cancel_sync 语义（安全终止、保留已拉取数据、账户可重试不残留幽灵态）。 */
  @Local syncingAccountId: number = -1;
  @Local fetchedCount: number = 0;
  @Local cancelRequested: boolean = false;
  /** 项目协调 16:37 补充指令：夹级进度（FolderSynced 逐夹计数 / listFolders 总夹数快照）；
   *  foldersTotal <= 0（取不到）→ 半确定指示 + 「已收 N 封」文案兜底。 */
  @Local foldersDone: number = 0;
  @Local foldersTotal: number = -1;

  /** 资源字符串解析（支持 %1$s 等格式化占位符，args 顺序传参）。 */
  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  private applyPreset(idx: number): void {
    this.presetIdx = idx;
    const p = PRESETS[idx];
    this.imapHost = p.imapHost;
    // R-20261221-009（hint 化）：「其他 IMAP」端口初始值空 → TextInput placeholder '993'
    // 作 hint 占位（用户可直填 1143 等非标端口）；QQ/163 预填 993 不变（产品语义）。
    // R-20261221-009（hint 化）：「其他 IMAP/SMTP」端口初始值空 → TextInput placeholder 作 hint
    // （用户可直填非标端口）；QQ/163 预填 993/465 不变（产品语义）。
    this.imapPort = (p.id === 'other' ? '' : p.imapPort.toString());
    this.smtpHost = p.smtpHost;
    this.smtpPort = (p.id === 'other' ? '' : p.smtpPort.toString());
    // R-20261223-004：预设切回默认 SSL/TLS（QQ/163 及其他预设行为不变），并清旧测试结论
    this.imapSecurity = SEC_TLS;
    this.smtpSecurity = SEC_TLS;
    this.testResult = '';
    this.testOk = false;
  }

  private buildConfig(): AccountConfigInput {
    return {
      provider: 'imap',
      authType: this.authType,
      email: this.email,
      displayName: undefined,
      color: undefined,
      imapHost: this.imapHost,
      imapPort: Number(this.imapPort),
      // R-20261223-004：表单值透传账户配置加密字段（门面 security_from 已支持 tls/none）
      imapSecurity: this.imapSecurity,
      smtpHost: this.smtpHost,
      smtpPort: Number(this.smtpPort),
      smtpSecurity: this.smtpSecurity,
      syncWindowDays: 30
    } as AccountConfigInput;
  }

  /** OAuth2 档：需要浏览器授权 + core 注入的 CLIENT_ID，凭据必须是 `oauth2:` 前缀 token
   *  （core `jmail-api` OAUTH2_TOKEN_PREFIX 校验），本页无授权码交换回填 → 保存必然被 core 拒绝。 */
  private isOauth2(): boolean {
    return this.authType === AUTH_OAUTH2;
  }

  /** 切换认证方式：清掉上一档的连接测试结论，避免「密码测过 OK」被 OAuth2 档继承。 */
  private setAuthType(next: string): void {
    if (this.authType === next) {
      return;
    }
    this.authType = next;
    this.testResult = '';
    this.testOk = false;
    this.errorText = '';
  }

  /** 保存前的 OAuth2 拦截提示（按钮禁用之外的第二道闸：防状态竞态/未来接线遗漏）。 */
  private oauth2BlockText(): string {
    return this.resStr($r('app.string.wizard_oauth2_hint'));
  }

  /** R-20261223-004：切加密方式——清旧测试结论（跨档结论不继承）；明文档端口 hint 动态切换。 */
  private setSecurity(target: 'imap' | 'smtp', next: string): void {
    if (target === 'imap') {
      if (this.imapSecurity === next) {
        return;
      }
      this.imapSecurity = next;
    } else {
      if (this.smtpSecurity === next) {
        return;
      }
      this.smtpSecurity = next;
    }
    this.testResult = '';
    this.testOk = false;
  }

  /** R-20261223-004：端口 hint（placeholder）随加密档变化：明文建议 143/25，SSL/TLS 维持 993/465。 */
  private portHint(target: 'imap' | 'smtp'): string {
    if (target === 'smtp') {
      return this.smtpSecurity === SEC_NONE ? PORT_HINT_NONE_SMTP : PORT_HINT_SMTP_TLS;
    }
    return this.imapSecurity === SEC_NONE ? PORT_HINT_NONE_IMAP : PORT_HINT_TLS;
  }

  private inputValid(): boolean {
    // OAuth2 档无密码可填（凭据来自浏览器授权换取的 token），只校验地址与服务器；
    // 应用专用密码档保持原口径（密码必填）。
    const secretOk = this.isOauth2() ? true : this.secret.length > 0;
    // R-20261221-009：端口 hint 化后空串合法存在于输入框（placeholder 语义）——
    // Number('') === 0 且 !isNaN，必须显式 >0 才算有效（防 0 端口入库）。
    return this.email.includes('@') && secretOk && this.imapHost.length > 0
      && this.smtpHost.length > 0 && Number(this.imapPort) > 0 && Number(this.smtpPort) > 0;
  }

  /** 入库可用性（OAuth2 档恒不可用：core 现在会拒绝无 `oauth2:` 前缀的凭据）。 */
  private canSubmit(): boolean {
    return this.inputValid() && this.testOk && !this.adding && !this.isOauth2();
  }

  private async runTest(): Promise<void> {
    this.testing = true;
    this.errorText = '';
    this.testResult = '';
    try {
      const r: ConnectionTestDto = await JmailRepository.testConnection(this.buildConfig(), this.secret);
      this.testOk = r.imapOk && r.smtpOk;
      // 结果行资源化（术语对齐 Android wizard_test_imap_ok/fail、wizard_test_smtp_ok/fail）：
      // 标签走四语资源；detail 原文直出；detail 为空时不追加冒号段
      const imapLabel = this.resStr(r.imapOk ? $r('app.string.wizard_test_imap_ok') : $r('app.string.wizard_test_imap_fail'));
      const smtpLabel = this.resStr(r.smtpOk ? $r('app.string.wizard_test_smtp_ok') : $r('app.string.wizard_test_smtp_fail'));
      const seg = (label: string, d: string): string => d !== '' ? `${label}: ${d}` : label;
      this.testResult = `${seg(imapLabel, r.imapDetail)}; ${seg(smtpLabel, r.smtpDetail)}`;
    } catch (e) {
      this.testOk = false;
      this.errorText = (e as Error).message;
    }
    this.testing = false;
  }

  private async runAddAndSync(): Promise<void> {
    // OAuth2 档保存前置拦截（不落库、不打 core，提示直出说明文案）
    if (this.isOauth2()) {
      this.errorText = this.oauth2BlockText();
      return;
    }
    this.adding = true;
    this.errorText = '';
    this.syncProgress = '';
    this.fetchedCount = 0;
    this.cancelRequested = false;
    this.foldersDone = 0;
    this.foldersTotal = -1;
    this.syncingAccountId = -1;
    try {
      const accountId = await JmailRepository.addAccount(this.buildConfig(), this.secret);
      this.syncingAccountId = accountId;
      this.syncProgress = this.resStr($r('app.string.wizard_stage_connecting'));
      // 进度条分母 = 账户总夹数快照（添加成功后已落库）；取失败退半确定指示，不阻断主流程。
      try {
        this.foldersTotal = (await JmailRepository.listFolders(accountId)).length;
      } catch (err) {
        this.foldersTotal = -1;
        hilog.warn(0x0000, 'WizardProgress', 'listFolders failed: %{public}s', (err as Error).message);
      }
      const report = await JmailRepository.syncAccount(accountId, (ev): void => {
        // 按事件 kind 归位阶段文案（与 Android wizard_* 同语义键）
        if (ev.kind === 'Started') {
          this.syncProgress = this.resStr($r('app.string.wizard_stage_connecting'));
        } else if (ev.kind === 'MessageFetched') {
          this.fetchedCount += 1;
          this.syncProgress = this.resStr($r('app.string.wizard_stage_syncing_n'),
            String(this.fetchedCount));
        } else if (ev.kind === 'FolderSynced') {
          // 项目协调 16:37 补充指令：逐夹完成计数 → 进度条分子（事件/快照竞态由纯函数钳满格兜底）
          this.foldersDone += 1;
          if (this.syncProgress === '') {
            this.syncProgress = this.resStr($r('app.string.wizard_stage_syncing_n'), '0');
          }
        } else if (ev.kind === 'Cancelled') {
          this.syncProgress = this.resStr($r('app.string.wizard_stage_cancelled'));
        }
      });
      this.syncProgress = this.resStr($r('app.string.wizard_sync_done'),
        String(report.pulledNew), String(report.flagsUpdated));
      this.adding = false;
      this.syncingAccountId = -1;
      this.onFinished();
    } catch (e) {
      this.errorText = (e as Error).message;
      this.adding = false;
      this.syncingAccountId = -1;
    }
  }

  /** 取消首同步（cancel_sync 安全终止；core 返回后已拉取数据保留、账户可重试）。 */
  private async requestCancelSync(): Promise<void> {
    if (this.syncingAccountId < 0 || this.cancelRequested) {
      return;
    }
    this.cancelRequested = true;
    try {
      await JmailRepository.cancelSync(this.syncingAccountId);
    } catch (e) {
      this.errorText = (e as Error).message;
    }
  }

  /** 按 field 键名取当前字段值（TextInput 受控显示值）。 */
  private fieldValue(field: string): string {
    if (field === FIELD_EMAIL) {
      return this.email;
    }
    if (field === FIELD_SECRET) {
      return this.secret;
    }
    if (field === FIELD_IMAP_HOST) {
      return this.imapHost;
    }
    if (field === FIELD_IMAP_PORT) {
      return this.imapPort;
    }
    if (field === FIELD_SMTP_HOST) {
      return this.smtpHost;
    }
    return this.smtpPort; // FIELD_SMTP_PORT
  }

  /** 字段行：label 走四语资源；onChange 严格按 field 键名路由（label 是随语言变化的文案，
   *  按文案路由在 EN/KO 下必然失灵——终审 P1 点名项）。标签 minWidth 76 对齐下限 + 弹性加宽
   *  （EN "Email address"/韩文最长标签单行不折行不裁切，TextInput layoutWeight(1) 吸收余宽）。 */
  @Builder
  fieldRow(label: ResourceStr, placeholder: ResourceStr, field: string, isNumber: boolean) {
    Row({ space: 10 }) {
      Text(label)
        .fontSize(LABEL_SIZE)
        .constraintSize({ minWidth: LABEL_MIN_WIDTH })
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .fontColor($r('app.color.c_text'))
      TextInput({ text: this.fieldValue(field), placeholder: placeholder })
        .fontSize(14)
        .height($r('app.float.mobile_touch_target_min'))
        .layoutWeight(1)
        .backgroundColor($r('app.color.c_surface_alt'))
        .borderRadius($r('app.float.r_lg'))
        .type(isNumber ? InputType.NUMBER_DECIMAL : InputType.Normal)
        .onChange((v: string) => {
          if (field === FIELD_EMAIL) {
            this.email = v;
          } else if (field === FIELD_SECRET) {
            this.secret = v;
          } else if (field === FIELD_IMAP_HOST) {
            this.imapHost = v;
          } else if (field === FIELD_IMAP_PORT) {
            this.imapPort = v;
          } else if (field === FIELD_SMTP_HOST) {
            this.smtpHost = v;
          } else if (field === FIELD_SMTP_PORT) {
            this.smtpPort = v;
          }
        })
    }
    .width('100%')
  }

  /** 已填内容判定（含连接测试结果）：有内容才需要"放弃填写？"确认。 */
  private hasInput(): boolean {
    return this.email !== '' || this.secret !== '' || this.imapHost !== '' || this.smtpHost !== ''
      || this.testResult !== '' || this.errorText !== '';
  }

  /** 返回请求：入库中禁止退出；无输入直接返回；有输入先确认。 */
  private requestBack(): void {
    if (this.adding) {
      return;
    }
    if (!this.hasInput()) {
      this.onBack();
      return;
    }
    this.confirmDiscard = true;
  }

  /** 认证方式行（应用专用密码 / OAuth2）：Radio 分组互斥，选中即改写 buildConfig().authType；
   *  OAuth2 档下密码框由调用点隐藏（token 不再由用户手填）。 */
  @Builder
  authTypeRow() {
    Column({ space: 6 }) {
      Text($r('app.string.wizard_auth_type'))
        .fontSize(LABEL_SIZE)
        .constraintSize({ minWidth: LABEL_MIN_WIDTH })
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .fontColor($r('app.color.c_text'))
        .width('100%')
      Row({ space: 16 }) {
        Row({ space: 4 }) {
          Radio({ value: AUTH_APP_PASSWORD, group: AUTH_RADIO_GROUP })
            .checked(this.authType === AUTH_APP_PASSWORD)
            .width(22)
            .height(22)
            .radioStyle({ checkedBackgroundColor: $r('app.color.c_primary') })
            .onChange((isChecked: boolean) => {
              if (isChecked) {
                this.setAuthType(AUTH_APP_PASSWORD);
              }
            })
          Text($r('app.string.wizard_auth_app_password'))
            .fontSize(LABEL_SIZE)
            .fontColor($r('app.color.c_text'))
        }

        Row({ space: 4 }) {
          Radio({ value: AUTH_OAUTH2, group: AUTH_RADIO_GROUP })
            .checked(this.authType === AUTH_OAUTH2)
            .width(22)
            .height(22)
            .radioStyle({ checkedBackgroundColor: $r('app.color.c_primary') })
            .onChange((isChecked: boolean) => {
              if (isChecked) {
                this.setAuthType(AUTH_OAUTH2);
              }
            })
          Text($r('app.string.wizard_auth_oauth2'))
            .fontSize(LABEL_SIZE)
            .fontColor($r('app.color.c_text'))
        }
      }
      .width('100%')
    }
    .alignItems(HorizontalAlign.Start)
    .width('100%')
  }

  /** R-20261223-004：加密方式行（OptionChip 同款形态：选中 primary 底白字/未选 surfaceAlt 底正文色，
   *  胶囊圆角；两态 SSL/TLS 默认 + 无加密明文）。文案走 tokens/资源，无新色值。 */
  @Builder
  securityRow(label: ResourceStr, target: 'imap' | 'smtp', current: string) {
    Column({ space: 6 }) {
      Text(label)
        .fontSize(LABEL_SIZE)
        .constraintSize({ minWidth: LABEL_MIN_WIDTH })
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .fontColor($r('app.color.c_text'))
        .width('100%')
      Row({ space: 8 }) {
        OptionChip({
          label: $r('app.string.wizard_sec_tls'),
          active: current === SEC_TLS,
          onTap: () => this.setSecurity(target, SEC_TLS)
        })
        OptionChip({
          label: $r('app.string.wizard_sec_none'),
          active: current === SEC_NONE,
          onTap: () => this.setSecurity(target, SEC_NONE)
        })
      }
      .width('100%')
    }
    .alignItems(HorizontalAlign.Start)
    .width('100%')
  }

  build() {
    Column() {
      // 顶栏 56vp：← 返回（44 触控）+ 标题
      Row({ space: 4 }) {
        Text('←')
          .fontSize(22)
          .width($r('app.float.mobile_touch_target_min'))
          .height($r('app.float.mobile_touch_target_min'))
          .textAlign(TextAlign.Center)
          .fontColor($r('app.color.c_text'))
          .accessibilityText(this.resStr($r('app.string.common_close')))
          .onClick(() => this.requestBack())
        Text($r('app.string.wizard_title'))
          .fontSize(16)
          .fontWeight(600)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
      }
      .width('100%')
      .height($r('app.float.mobile_top_bar_height'))
      .padding({ left: 4, right: 16 })
      .backgroundColor($r('app.color.c_surface'))

      // 放弃填写确认条（L1 语义内联版：不做"点了就走"的破坏性返回）
      if (this.confirmDiscard) {
        Column({ space: 8 }) {
          Text($r('app.string.wizard_discard_title'))
            .fontSize(13)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .width('100%')
          Row({ space: 8 }) {
            Button($r('app.string.wizard_discard_keep'))
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_surface_alt'))
              .fontColor($r('app.color.c_text'))
              .fontSize(14)
              .layoutWeight(1)
              .onClick(() => {
                this.confirmDiscard = false;
              })
            Button($r('app.string.wizard_discard_leave'))
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_danger'))
              .fontColor($r('app.color.c_on_brand'))
              .fontSize(14)
              .layoutWeight(1)
              .onClick(() => {
                this.confirmDiscard = false;
                this.onBack();
              })
          }
          .width('100%')
        }
        .width('100%')
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 10,
          bottom: 10
        })
        .backgroundColor($r('app.color.c_surface_alt'))
      }

      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)

      Scroll() {
        Column({ space: 12 }) {
          // 快捷预设 chips（label 四语资源；key 用稳定 id）
          Row({ space: 8 }) {
            ForEach(PRESETS, (p: PresetItem, idx: number) => {
              Text(p.label)
                .fontSize(13)
                .fontColor(this.presetIdx === idx ? $r('app.color.c_on_brand') : $r('app.color.c_text'))
                .backgroundColor(this.presetIdx === idx ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_pill'))
                .height(28)
.constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
                .padding({ left: 12, right: 12 })
                .onClick(() => this.applyPreset(idx))
            }, (p: PresetItem) => p.id)
          }
          .width('100%')

          this.authTypeRow()
          this.fieldRow($r('app.string.wizard_email'), 'user@example.com', FIELD_EMAIL, false)
          // OAuth2 档：隐藏密码框，改为说明文案（同 Android wizard_preset_oauth2_hint 语义）
          if (this.isOauth2()) {
            Text(this.oauth2BlockText())
              .fontSize(12)
              .fontColor($r('app.color.c_warning'))
              .width('100%')
          } else {
            this.fieldRow($r('app.string.wizard_secret'), $r('app.string.wizard_secret_hint'), FIELD_SECRET, false)
          }
          this.fieldRow($r('app.string.wizard_imap'), 'imap.example.com', FIELD_IMAP_HOST, false)
          // R-20261223-004：IMAP 加密选择器（SSL/TLS 默认 | 无加密明文）
          this.securityRow($r('app.string.wizard_imap_security'), 'imap', this.imapSecurity)
          this.fieldRow($r('app.string.wizard_imap_port'), this.portHint('imap'), FIELD_IMAP_PORT, true)
          this.fieldRow($r('app.string.wizard_smtp'), 'smtp.example.com', FIELD_SMTP_HOST, false)
          // R-20261223-004：SMTP 加密选择器（同款两态）
          this.securityRow($r('app.string.wizard_smtp_security'), 'smtp', this.smtpSecurity)
          this.fieldRow($r('app.string.wizard_smtp_port'), this.portHint('smtp'), FIELD_SMTP_PORT, true)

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

          // R-20261221-001 项目协调 16:37 补充指令：首同步真进度条——夹级确定条
          // （Progress Linear，token 色；OtaUpdatePane:427 同款形态），foldersTotal 取不到
          // 退 LoadingProgress 半确定指示（Index.ets 同款组件）。「已收 N 封」文案照旧兜底。
          if (this.adding) {
            // build() 内禁局部变量声明（ArkTS 约束）：纯函数直接内联判定
            if (wizardProgress(this.foldersDone, this.foldersTotal).indeterminate) {
              LoadingProgress()
                .width(24)
                .height(24)
                .color($r('app.color.c_primary'))
            } else {
              Progress({
                value: wizardProgress(this.foldersDone, this.foldersTotal).percent,
                total: 100,
                type: ProgressType.Linear
              })
                .width('100%')
                .color($r('app.color.c_primary'))
            }
          }

          // R-20261221-001：首同步可取消（cancel_sync 安全终止；令牌零新色值）
          if (this.adding && this.syncingAccountId >= 0 && !this.cancelRequested) {
            Button($r('app.string.wizard_cancel_sync'))
              .width('100%')
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_surface_alt'))
              .fontColor($r('app.color.c_text'))
              .fontSize(14)
              .onClick(() => {
                this.requestCancelSync();
              })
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

          // 入库 + 首同步（OAuth2 档禁用：core 现在拒绝无 `oauth2:` 前缀的凭据）
          Button($r('app.string.wizard_add_sync'))
            .width('100%')
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor($r('app.color.c_on_brand'))
            .enabled(this.canSubmit())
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
