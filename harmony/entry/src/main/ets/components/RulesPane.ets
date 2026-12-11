/**
 * 过滤规则页（M3-W5：docs/02 R-052 规则引擎 + core listRules/createRule/updateRule/deleteRule）。
 *
 * 表单字段按 core `RuleInput` 真值（records.rs）：
 *   name / priority / trigger(incoming|manual|both) / conditions[] / actions[] / stopProcessing
 *   条件 field ∈ subject|from|to|has_attachment|risk_flags（jmail-rules condition_fields；
 *   **core 不支持"大小"条件**，故表单不提供该选项）
 *   op ∈ contains|equals|starts_with|is_set
 *   动作 kind ∈ move_to_folder|mark_read|mark_starred|add_label|delete_local|notify
 *   （move_to_folder 的 param = 文件夹 rowid；add_label 的 param = label id）
 *
 * 交互：列表（启停态展示 / 编辑 / 删除二次确认）+ 内联表单（新建与编辑共用）。
 * 校验：名称空、动作参数缺失 → 行内红字（不静默）；核心拒绝的原文同样上浮。
 *
 * 注：core 目前未把 `setRuleEnabled` 导出到 NAPI，启停开关点按会明确提示"需核心接口"，
 * 不做看起来生效的假切换（同一规则可用"编辑 → 停用"落地前不引入静默失败）。
 */

import { common } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

import { JmailRepository } from '../commons/core/JmailRepository';
import { AccountDto, RuleActionDto, RuleConditionDto, RuleDto, RuleInputDto } from '../commons/core/JmailDtos';
import { toast } from '../commons/Toast';
import { SubPageHeader } from './SettingsSubPanes';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'RulesPane';

/** 条件字段（与 core condition_fields::ALL 对齐；不含 size——core 无此字段）。 */
const FIELDS: string[] = ['subject', 'from', 'to', 'has_attachment'];
/** 操作符（core OPS）。 */
const OPS: string[] = ['contains', 'equals', 'starts_with', 'is_set'];
/** 动作（core action_kinds）。 */
const KINDS: string[] = ['move_to_folder', 'mark_read', 'mark_starred', 'add_label', 'delete_local', 'notify'];
/** 触发时机。 */
const TRIGGERS: string[] = ['incoming', 'manual', 'both'];
const DEFAULT_PRIORITY: number = 100;

@ComponentV2
export struct RulesPane {
  @Param onBack: () => void = () => {
  };
  @Local rules: RuleDto[] = [];
  @Local accounts: AccountDto[] = [];
  /** 列表过滤：-1 = 全部（全局 + 各账号）。 */
  @Local filterAccountId: number = -1;
  @Local loading: boolean = false;
  @Local busy: boolean = false;
  @Local errorText: string = '';

  // ── 表单 ──
  @Local formOpen: boolean = false;
  @Local editingId: number = -1;
  @Local fName: string = '';
  @Local fPriority: string = `${DEFAULT_PRIORITY}`;
  @Local fTrigger: string = 'incoming';
  @Local fField: string = 'subject';
  @Local fOp: string = 'contains';
  @Local fValue: string = '';
  @Local fKind: string = 'mark_read';
  @Local fParam: string = '';
  @Local fStop: boolean = false;
  @Local nameError: string = '';
  @Local paramError: string = '';
  @Local confirmDeleteId: number = -1;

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
    this.loadAll();
  }

  private async loadAll(): Promise<void> {
    this.loading = true;
    this.errorText = '';
    try {
      this.accounts = await JmailRepository.listAccounts();
      await this.loadRules();
    } catch (e) {
      this.errorText = (e as Error).message;
    }
    this.loading = false;
  }

  private async loadRules(): Promise<void> {
    try {
      this.rules = await JmailRepository.listRules(this.filterAccountId >= 0 ? this.filterAccountId : null);
    } catch (e) {
      this.rules = [];
      this.errorText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  private fieldLabel(field: string): Resource {
    if (field === 'from') {
      return $r('app.string.rule_field_from');
    }
    if (field === 'to') {
      return $r('app.string.rule_field_to');
    }
    if (field === 'has_attachment') {
      return $r('app.string.rule_field_attach');
    }
    return $r('app.string.rule_field_subject');
  }

  private kindLabel(kind: string): Resource {
    if (kind === 'move_to_folder') {
      return $r('app.string.rule_kind_move');
    }
    if (kind === 'mark_read') {
      return $r('app.string.rule_kind_mark_read');
    }
    if (kind === 'mark_starred') {
      return $r('app.string.rule_kind_mark_starred');
    }
    if (kind === 'add_label') {
      return $r('app.string.rule_kind_label');
    }
    if (kind === 'delete_local') {
      return $r('app.string.rule_kind_delete');
    }
    return $r('app.string.rule_kind_notify');
  }

  private triggerLabel(t: string): Resource {
    if (t === 'manual') {
      return $r('app.string.rule_trigger_manual');
    }
    if (t === 'both') {
      return $r('app.string.rule_trigger_both');
    }
    return $r('app.string.rule_trigger_incoming');
  }

  /** 规则摘要（条件数 · 动作数），列表行用。 */
  private summaryOf(r: RuleDto): string {
    return this.resStr($r('app.string.rule_summary_fmt'), `${r.conditions.length}`, `${r.actions.length}`,
      this.resStr(this.triggerLabel(r.trigger)));
  }

  private openNew(): void {
    this.formOpen = true;
    this.editingId = -1;
    this.fName = '';
    this.fPriority = `${DEFAULT_PRIORITY}`;
    this.fTrigger = 'incoming';
    this.fField = 'subject';
    this.fOp = 'contains';
    this.fValue = '';
    this.fKind = 'mark_read';
    this.fParam = '';
    this.fStop = false;
    this.nameError = '';
    this.paramError = '';
  }

  private openEdit(r: RuleDto): void {
    this.formOpen = true;
    this.editingId = r.id;
    this.fName = r.name;
    this.fPriority = `${r.priority}`;
    this.fTrigger = r.trigger;
    const c = r.conditions.length > 0 ? r.conditions[0] : null;
    this.fField = c !== null ? c.field : 'subject';
    this.fOp = c !== null ? c.op : 'contains';
    this.fValue = c !== null && c.value !== null ? c.value : '';
    const a = r.actions.length > 0 ? r.actions[0] : null;
    this.fKind = a !== null ? a.kind : 'mark_read';
    this.fParam = a !== null && a.param !== null ? a.param : '';
    this.fStop = r.stopProcessing;
    this.nameError = '';
    this.paramError = '';
  }

  /** 校验：名称必填；move_to_folder / add_label 必须给参数；is_set 不需要取值。 */
  private validate(): boolean {
    this.nameError = '';
    this.paramError = '';
    if (this.fName.trim() === '') {
      this.nameError = this.resStr($r('app.string.rule_error_name'));
      return false;
    }
    if ((this.fKind === 'move_to_folder' || this.fKind === 'add_label') && this.fParam.trim() === '') {
      this.paramError = this.resStr($r('app.string.rule_error_param'));
      return false;
    }
    return true;
  }

  private buildInput(): RuleInputDto {
    const cond: RuleConditionDto = {
      field: this.fField,
      op: this.fOp,
      value: this.fOp === 'is_set' ? null : this.fValue
    };
    const act: RuleActionDto = {
      kind: this.fKind,
      param: this.fKind === 'move_to_folder' || this.fKind === 'add_label' ? this.fParam.trim() : null
    };
    const priority = Number(this.fPriority);
    return {
      accountId: this.filterAccountId >= 0 ? this.filterAccountId : null,
      name: this.fName.trim(),
      priority: isNaN(priority) ? DEFAULT_PRIORITY : priority,
      trigger: this.fTrigger,
      conditions: [cond],
      actions: [act],
      stopProcessing: this.fStop
    } as RuleInputDto;
  }

  private async save(): Promise<void> {
    if (this.busy || !this.validate()) {
      return;
    }
    this.busy = true;
    this.errorText = '';
    try {
      if (this.editingId >= 0) {
        await JmailRepository.updateRule(this.editingId, this.buildInput());
      } else {
        await JmailRepository.createRule(this.buildInput());
      }
      this.formOpen = false;
      toast(this.resStr($r('app.string.rule_saved')));
      await this.loadRules();
    } catch (e) {
      // 核心校验拒绝（非法 field/op/kind）原文上浮
      this.errorText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    this.busy = false;
  }

  private async remove(rule: RuleDto): Promise<void> {
    this.busy = true;
    try {
      await JmailRepository.deleteRule(rule.id);
      this.confirmDeleteId = -1;
      toast(this.resStr($r('app.string.rule_deleted')));
      await this.loadRules();
    } catch (e) {
      this.errorText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    this.busy = false;
  }

  /**
   * 启停（真调用 core setRuleEnabled）：乐观更新 → 失败回滚原值 + 原文 toast。
   * 停用规则在引擎侧永不命中（jmail-rules：enabled=false → rule_matches 恒 false）。
   */
  private async onToggleEnabled(rule: RuleDto, next: boolean): Promise<void> {
    if (this.busy) {
      return;
    }
    const original = rule.enabled;
    for (const r of this.rules) {
      if (r.id === rule.id) {
        r.enabled = next;
      }
    }
    this.rules = this.rules.slice(0);
    this.busy = true;
    try {
      await JmailRepository.setRuleEnabled(rule.id, next);
    } catch (e) {
      for (const r of this.rules) {
        if (r.id === rule.id) {
          r.enabled = original; // 回滚：不留假状态
        }
      }
      this.rules = this.rules.slice(0);
      this.errorText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    this.busy = false;
  }

  @Builder
  chipRow(values: string[], current: string, group: string) {
    Scroll() {
      Row({ space: 6 }) {
        ForEach(values, (v: string) => {
          Text(this.resStr(this.labelOfValue(group, v)))
            .fontSize(12)
            .maxLines(1)
            .fontColor(current === v ? $r('app.color.c_on_brand') : $r('app.color.c_text'))
            .backgroundColor(current === v ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
            .borderRadius($r('app.float.r_pill'))
            .height(28)
            .constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
            .padding({ left: 12, right: 12 })
            .textAlign(TextAlign.Center)
            .onClick(() => {
              this.pickChip(group, v);
            })
        }, (v: string) => `${group}-${v}`)
      }
    }
    .scrollable(ScrollDirection.Horizontal)
    .scrollBar(BarState.Off)
    .width('100%')
  }

  /** chip 文案按 group 解析（避免 @Builder 收函数参数）。 */
  private labelOfValue(group: string, v: string): Resource {
    if (group === 'trigger') {
      return this.triggerLabel(v);
    }
    if (group === 'field') {
      return this.fieldLabel(v);
    }
    if (group === 'kind') {
      return this.kindLabel(v);
    }
    if (v === 'equals') {
      return $r('app.string.rule_op_equals');
    }
    if (v === 'starts_with') {
      return $r('app.string.rule_op_starts');
    }
    if (v === 'is_set') {
      return $r('app.string.rule_op_is_set');
    }
    return $r('app.string.rule_op_contains');
  }

  /** chip 选择分发（@Builder 不收函数参数，统一按 group 回派）。 */
  private pickChip(group: string, value: string): void {
    if (group === 'field') {
      this.fField = value;
      if (value === 'has_attachment') {
        this.fOp = 'is_set'; // 附件布尔条件只有 is_set 语义
      }
      return;
    }
    if (group === 'op') {
      this.fOp = value;
      return;
    }
    if (group === 'kind') {
      this.fKind = value;
      return;
    }
    if (group === 'trigger') {
      this.fTrigger = value;
    }
  }

  @Builder
  form() {
    Column({ space: 8 }) {
      Text($r('app.string.rule_name'))
        .fontSize(13)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
      TextInput({ text: this.fName, placeholder: $r('app.string.rule_name_hint') })
        .fontSize(14)
        .height($r('app.float.mobile_touch_target_min'))
        .width('100%')
        .backgroundColor($r('app.color.c_surface_alt'))
        .borderRadius($r('app.float.r_lg'))
        .onChange((v: string) => {
          this.fName = v;
          this.nameError = '';
        })
      if (this.nameError !== '') {
        Text(this.nameError)
          .fontSize(12)
          .fontColor($r('app.color.c_danger'))
          .width('100%')
      }

      Row({ space: 8 }) {
        Text($r('app.string.rule_priority'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
        TextInput({ text: this.fPriority, placeholder: `${DEFAULT_PRIORITY}` })
          .fontSize(14)
          .type(InputType.Number)
          .height($r('app.float.mobile_touch_target_min'))
          .width(96)
          .backgroundColor($r('app.color.c_surface_alt'))
          .borderRadius($r('app.float.r_lg'))
          .onChange((v: string) => {
            this.fPriority = v;
          })
      }
      .width('100%')

      Text($r('app.string.rule_trigger'))
        .fontSize(13)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
      this.chipRow(TRIGGERS, this.fTrigger, 'trigger')

      Text($r('app.string.rule_condition'))
        .fontSize(13)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
      this.chipRow(FIELDS, this.fField, 'field')
      this.chipRow(OPS, this.fOp, 'op')
      if (this.fOp !== 'is_set') {
        TextInput({ text: this.fValue, placeholder: $r('app.string.rule_value_hint') })
          .fontSize(14)
          .height($r('app.float.mobile_touch_target_min'))
          .width('100%')
          .backgroundColor($r('app.color.c_surface_alt'))
          .borderRadius($r('app.float.r_lg'))
          .onChange((v: string) => {
            this.fValue = v;
          })
      }

      Text($r('app.string.rule_action'))
        .fontSize(13)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
      this.chipRow(KINDS, this.fKind, 'kind')
      if (this.fKind === 'move_to_folder' || this.fKind === 'add_label') {
        TextInput({ text: this.fParam, placeholder: $r('app.string.rule_param_hint') })
          .fontSize(14)
          .height($r('app.float.mobile_touch_target_min'))
          .width('100%')
          .backgroundColor($r('app.color.c_surface_alt'))
          .borderRadius($r('app.float.r_lg'))
          .onChange((v: string) => {
            this.fParam = v;
            this.paramError = '';
          })
        if (this.paramError !== '') {
          Text(this.paramError)
            .fontSize(12)
            .fontColor($r('app.color.c_danger'))
            .width('100%')
        }
      }

      Row({ space: 8 }) {
        Text($r('app.string.rule_stop'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
        Toggle({ type: ToggleType.Switch, isOn: this.fStop })
          .selectedColor($r('app.color.c_primary'))
          .switchPointColor($r('app.color.c_on_brand'))
          .height($r('app.float.mobile_touch_target_min'))
          .onChange((isOn: boolean) => {
            this.fStop = isOn;
          })
      }
      .width('100%')

      Row({ space: 8 }) {
        Button($r('app.string.common_cancel'))
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_surface_alt'))
          .fontColor($r('app.color.c_text'))
          .fontSize(14)
          .layoutWeight(1)
          .onClick(() => {
            this.formOpen = false;
          })
        Button($r('app.string.rule_save'))
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .layoutWeight(1)
          .enabled(!this.busy)
          .onClick(() => {
            this.save();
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
    .backgroundColor($r('app.color.c_surface'))
    .alignItems(HorizontalAlign.Start)
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.rules_title'), onBack: () => this.onBack() })

      Row({ space: 8 }) {
        Button($r('app.string.rule_new'))
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .enabled(!this.busy)
          .onClick(() => {
            this.openNew();
          })
        Text(`${this.rules.length}`)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .layoutWeight(1)
      }
      .width('100%')
      .padding({
        left: $r('app.float.mobile_gutter_edge'),
        right: $r('app.float.mobile_gutter_edge'),
        top: 8,
        bottom: 8
      })

      if (this.formOpen) {
        this.form()
      }

      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)

      if (this.loading) {
        LoadingProgress()
          .width(28)
          .height(28)
          .color($r('app.color.c_primary'))
          .margin({ top: 32 })
      } else if (this.rules.length === 0) {
        Text($r('app.string.rules_empty'))
          .fontSize(14)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
          .textAlign(TextAlign.Center)
          .margin({ top: 32 })
      } else {
        List({ space: 0 }) {
          ForEach(this.rules, (r: RuleDto) => {
            ListItem() {
              Column({ space: 4 }) {
                Row({ space: 8 }) {
                  Text(r.name)
                    .fontSize(14)
                    .fontWeight(600)
                    .fontColor($r('app.color.c_text'))
                    .layoutWeight(1)
                    .maxLines(1)
                    .textOverflow({ overflow: TextOverflow.Ellipsis })
                  Text(r.enabled ? '✓' : '✕')
                    .fontSize(12)
                    .fontColor(r.enabled ? $r('app.color.c_success') : $r('app.color.c_text_secondary'))
                  Toggle({ type: ToggleType.Switch, isOn: r.enabled })
                    .selectedColor($r('app.color.c_primary'))
                    .switchPointColor($r('app.color.c_on_brand'))
                    .height($r('app.float.mobile_touch_target_min'))
                    .onChange((isOn: boolean) => {
                      this.onToggleEnabled(r, isOn);
                    })
                }
                .width('100%')
                Text(this.summaryOf(r))
                  .fontSize(12)
                  .fontColor($r('app.color.c_text_secondary'))
                  .width('100%')
                  .maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
                Row({ space: 8 }) {
                  Text($r('app.string.rule_edit'))
                    .fontSize(12)
                    .fontColor($r('app.color.c_primary'))
                    .height($r('app.float.mobile_touch_target_min'))
                    .padding({ left: 8, right: 8 })
                    .textAlign(TextAlign.Center)
                    .onClick(() => {
                      this.openEdit(r);
                    })
                  Text($r('app.string.common_delete'))
                    .fontSize(12)
                    .fontColor($r('app.color.c_danger'))
                    .height($r('app.float.mobile_touch_target_min'))
                    .padding({ left: 8, right: 8 })
                    .textAlign(TextAlign.Center)
                    .onClick(() => {
                      this.confirmDeleteId = r.id;
                    })
                }
                .width('100%')
                if (this.confirmDeleteId === r.id) {
                  Row({ space: 8 }) {
                    Text(this.resStr($r('app.string.rule_delete_confirm_fmt'), r.name))
                      .fontSize(12)
                      .fontColor($r('app.color.c_text'))
                      .layoutWeight(1)
                      .maxLines(2)
                    Button($r('app.string.common_delete'))
                      .height($r('app.float.mobile_touch_target_min'))
                      .backgroundColor($r('app.color.c_danger'))
                      .fontColor($r('app.color.c_on_brand'))
                      .fontSize(13)
                      .onClick(() => {
                        this.remove(r);
                      })
                  }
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
            }
          }, (r: RuleDto) => `rule-${r.id}`)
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
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 8,
            bottom: 8
          })
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}
