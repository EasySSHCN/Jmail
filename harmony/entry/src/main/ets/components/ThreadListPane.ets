/**
 * 会话列表窗格（docs/10 §2.1 邮箱 Tab 主体 / §4 #4-#6/#12 组件映射）。
 * 结构：顶栏 56vp（☰ 开抽屉 / 标题=当前位置 / 搜索 / 刷新同步）→ 同步芯片行 20vp →
 * 会话 List（行高 72vp、头像 40vp、未读=发件人 700+主题 600+primary badge、摘要单行省略）→ FAB 56vp（右下 absolute）。
 * 选中态（DESIGN.md v1.1 §4 列表 compact 选中态变体）：
 *   compact = 整行 surfaceAlt 底 + primary 文字；medium/expanded = 左侧 3px primary 内嵌条。
 * ThreadListView：lg 三栏形态的纯列表列复用（无 ☰/FAB，expanded 无 Tab 语义 docs/10 §11）。
 * 数据 M3 W1~W2 起经 commons/core（NAPI）真数据注入；同步芯片接真同步态（idle/syncing/failed）。
 */

import { ThreadItem } from '../model/MailModels';

const LIST_HEADER_H: number = 44;

@ComponentV2
export struct ThreadListPane {
  @Param title: ResourceStr = $r('app.string.top_bar_title_inbox');
  @Param threads: ThreadItem[] = [];
  @Param selectedIndex: number = -1;
  @Param compact: boolean = true;
  /** 同步态：idle | syncing | failed（docs/10 §4-12：同步中圆环+文案，完成消失；失败常驻 warning）。 */
  @Param syncState: string = 'idle';
  @Param syncText: string = '';
  @Param onSelect: (idx: number) => void = (idx: number) => {
  };
  @Param onCompose: () => void = () => {
  };
  @Param onToggleDrawer: () => void = () => {
  };
  @Param onOpenSearch: () => void = () => {
  };
  @Param onSync: () => void = () => {
  };

  build() {
    Stack({ alignContent: Alignment.BottomEnd }) {
      Column() {
        // 顶栏 56vp（mobile.top_bar_height）
        Row({ space: 4 }) {
          Text('☰')
            .fontSize(22)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
            .onClick(() => this.onToggleDrawer())
          Text(this.title)
            .fontSize(16)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          Text('🔍')
            .fontSize(18)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
            .onClick(() => this.onOpenSearch())
          Text('⟳')
            .fontSize(18)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
            .onClick(() => this.onSync())
        }
        .width('100%')
        .height($r('app.float.mobile_top_bar_height'))
        .padding({ left: 4, right: 8 })
        .backgroundColor($r('app.color.c_surface'))

        // 同步芯片行 20vp（mobile.sync_chip_height；§4-12：同步中圆环+账户名，完成消失；失败常驻可点）
        if (this.syncState === 'syncing') {
          Row({ space: 6 }) {
            Text('◌')
              .fontSize(12)
              .fontColor($r('app.color.c_primary'))
            Text(this.syncText !== '' ? this.syncText : $r('app.string.sync_chip_syncing'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
          }
          .width('100%')
          .height($r('app.float.mobile_sync_chip_height'))
          .padding({ left: 16 })
          .backgroundColor($r('app.color.c_surface'))
        } else if (this.syncState === 'failed') {
          Row({ space: 6 }) {
            Text('!')
              .fontSize(12)
              .fontColor(Color.White)
              .backgroundColor($r('app.color.c_warning'))
              .borderRadius(8)
              .width(14)
              .height(14)
              .textAlign(TextAlign.Center)
            Text(this.syncText)
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
          }
          .width('100%')
          .height($r('app.float.mobile_sync_chip_height'))
          .padding({ left: 16 })
          .backgroundColor($r('app.color.c_surface'))
        } else {
          // idle：已同步静默态（完成消失口径 → 仅极简占位行）
          Row({ space: 6 }) {
            Text('●')
              .fontSize(10)
              .fontColor($r('app.color.c_success'))
            Text($r('app.string.sync_chip_idle'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
          }
          .width('100%')
          .height($r('app.float.mobile_sync_chip_height'))
          .padding({ left: 16 })
          .backgroundColor($r('app.color.c_surface'))
        }

        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)

        // 会话列表（M3-W3+ 换 LazyForEach + 核心分页 + Refresh 下拉刷新）
        if (this.threads.length === 0) {
          EmptyListColumn()
        } else {
          List({ space: 0 }) {
            ForEach(this.threads, (item: ThreadItem, idx: number) => {
              ListItem() {
                ThreadRow({
                  item: item,
                  idx: idx,
                  selected: this.selectedIndex === idx,
                  compact: this.compact,
                  onSelect: (i: number): void => this.onSelect(i)
                })
              }
            }, (item: ThreadItem, idx: number) => `${idx}`)
          }
          .width('100%')
          .layoutWeight(1)
          .backgroundColor($r('app.color.c_surface'))
          .divider({
            strokeWidth: 1,
            color: $r('app.color.c_border'),
            startMargin: 64,
            endMargin: 24
          })
          .scrollBar(BarState.Auto)
        }
      }
      .width('100%')
      .height('100%')
      .alignItems(HorizontalAlign.Start)

      // 撰写 FAB 56vp（mobile.fab_size；absolute 右下，边距 = mobile.gutter_edge 24vp 手势起算边距）
      Button() {
        Text('✎')
          .fontSize(24)
          .fontColor(Color.White)
      }
      .type(ButtonType.Circle)
      .width($r('app.float.mobile_fab_size'))
      .height($r('app.float.mobile_fab_size'))
      .backgroundColor($r('app.color.c_primary'))
      .margin({
        right: $r('app.float.mobile_gutter_edge'),
        bottom: $r('app.float.mobile_gutter_edge')
      })
      .onClick(() => this.onCompose())
    }
    .width('100%')
    .height('100%')
  }
}

/** lg 三栏形态的纯列表列（expanded：无 Tab/无 FAB；顶部为列表栏标题占位，toolbar 完整版 M3-W3+）。 */
@ComponentV2
export struct ThreadListView {
  @Param threads: ThreadItem[] = [];
  @Param selectedIndex: number = -1;
  @Param onSelect: (idx: number) => void = (idx: number) => {
  };

  build() {
    Column() {
      Row({ space: 8 }) {
        Text($r('app.string.top_bar_title_inbox'))
          .fontSize(16)
          .fontWeight(600)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
        Text('⋯')
          .fontSize(18)
          .width($r('app.float.mobile_touch_target_min'))
          .height($r('app.float.mobile_touch_target_min'))
          .textAlign(TextAlign.Center)
          .fontColor($r('app.color.c_text'))
      }
      .width('100%')
      .height(LIST_HEADER_H)
      .padding({ left: 16, right: 8 })
      .backgroundColor($r('app.color.c_surface'))

      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)

      if (this.threads.length === 0) {
        EmptyListColumn()
      } else {
        List({ space: 0 }) {
          ForEach(this.threads, (item: ThreadItem, idx: number) => {
            ListItem() {
              ThreadRow({
                item: item,
                idx: idx,
                selected: this.selectedIndex === idx,
                compact: false,
                onSelect: (i: number): void => this.onSelect(i)
              })
            }
          }, (item: ThreadItem, idx: number) => `${idx}`)
        }
        .width('100%')
        .layoutWeight(1)
        .backgroundColor($r('app.color.c_surface'))
        .divider({
          strokeWidth: 1,
          color: $r('app.color.c_border'),
          startMargin: 64,
          endMargin: 24
        })
        .scrollBar(BarState.Auto)
      }
    }
    .width('100%')
    .height('100%')
    .alignItems(HorizontalAlign.Start)
  }
}

/** 会话行（72vp = mobile.thread_row_height；头像 40vp = mobile.avatar_size）。 */
@ComponentV2
struct ThreadRow {
  @Param item: ThreadItem = new ThreadItem('', '', '', '', false, 0, '', Color.Transparent);
  @Param idx: number = 0;
  @Param selected: boolean = false;
  @Param compact: boolean = true;
  @Param onSelect: (idx: number) => void = (idx: number) => {
  };

  private rowBg(): ResourceColor {
    if (this.selected && this.compact) {
      return $r('app.color.c_surface_alt'); // compact 选中：整行 surfaceAlt
    }
    return $r('app.color.c_surface');
  }

  private mainColor(): ResourceColor {
    if (this.selected && this.compact) {
      return $r('app.color.c_primary'); // compact 选中：primary 文字
    }
    return $r('app.color.c_text');
  }

  build() {
    Row({ space: 12 }) {
      // 头像 40vp 圆形色块
      Text(this.item.avatarText)
        .width($r('app.float.mobile_avatar_size'))
        .height($r('app.float.mobile_avatar_size'))
        .borderRadius('50%')
        .backgroundColor(this.item.avatarColor)
        .fontColor(Color.White)
        .fontSize(16)
        .fontWeight(600)
        .textAlign(TextAlign.Center)

      Column({ space: 2 }) {
        Row({ space: 8 }) {
          Text(this.item.from)
            .fontSize(14)
            .fontWeight(this.item.unread ? 700 : 400) // 字重纪律：700 仅未读发件人
            .fontColor(this.mainColor())
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          Text(this.item.time)
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width('100%')

        Row({ space: 6 }) {
          Text(this.item.subject)
            .fontSize(14)
            .fontWeight(this.item.unread ? 600 : 400) // 未读主题 600
            .fontColor(this.mainColor())
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          if (this.item.unread) {
            // 未读 badge：primary/unreadBadge 底白字 pill，min-width 18
            Text(this.item.unreadCount.toString())
              .fontSize(12)
              .fontColor(Color.White)
              .backgroundColor($r('app.color.c_unread_badge'))
              .borderRadius(9)
              .height(18)
              .padding({ left: 5, right: 5 })
              .constraintSize({ minWidth: 18 })
              .textAlign(TextAlign.Center)
          }
        }
        .width('100%')

        Text(this.item.snippet)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
    }
    .width('100%')
    .height($r('app.float.mobile_thread_row_height'))
    .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
    .alignItems(VerticalAlign.Center)
    .backgroundColor(this.rowBg())
    // medium/expanded 选中：左 3px primary 内嵌条（border 左边实现，非高亮块）
    .border({
      width: { left: this.selected && !this.compact ? 3 : 0 },
      color: { left: $r('app.color.c_primary') }
    })
    .onClick(() => this.onSelect(this.idx))
  }
}

/** 空态占位（docs/10 §4-21 空态体系 D4：品牌 logo 灰阶 + 引导文案；完整四类空态 M3-W7+）。 */
@ComponentV2
struct EmptyListColumn {
  build() {
    Column({ space: 10 }) {
      Image($r('app.media.icon'))
        .width(64)
        .height(64)
        .opacity(0.35)
      Text($r('app.string.empty_list'))
        .fontSize(16)
        .fontWeight(600)
        .fontColor($r('app.color.c_text_secondary'))
      Text($r('app.string.empty_list_note'))
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
    }
    .width('100%')
    .layoutWeight(1)
    .justifyContent(FlexAlign.Center)
    .backgroundColor($r('app.color.c_bg'))
  }
}
