/**
 * Jmail（捷妹儿）三栏自适应壳（M4 工程骨架占位）。
 * 断点策略对齐 docs/06-harmonyos.md §3.1：sm(<600vp) 单栏 / md(600–840vp) 双栏 / lg(≥840vp) 三栏。
 * 状态管理 V2（@ComponentV2 / @Local，API 12+）；GridRow breakpoints 窗口宽度驱动，切换不销毁列表组件（06 §11-8）。
 */
const FOLDER_SPAN_LG: number = 3;
const LIST_SPAN_SM: number = 4;
const LIST_SPAN_MD: number = 4;
const LIST_SPAN_LG: number = 5;
const READ_SPAN_MD: number = 4;
const READ_SPAN_LG: number = 4;

@Entry
@ComponentV2
struct Index {
  @Local bp: string = 'sm'; // sm | md | lg，由 GridRow onBreakpointChange 更新
  navStack: NavPathStack = new NavPathStack();

  build() {
    Navigation(this.navStack) {
      Column() {
        Text($r('app.string.app_name'))
          .fontSize(24)
          .fontWeight(FontWeight.Bold)
          .margin({ top: 16, bottom: 4 })
        Text($r('app.string.tagline'))
          .fontSize(13)
          .opacity(0.6)
          .margin({ bottom: 8 })
        GridRow({
          columns: { sm: 4, md: 8, lg: 12 },
          gutter: 12,
          breakpoints: { value: ['600vp', '840vp'], reference: BreakpointsReference.WindowSize }
        }) {
          if (this.bp === 'lg') {
            // 左栏：账户/文件夹树（可折叠，对应 01 §3.1 Ctrl+\ 的鸿蒙语义）
            GridCol({ span: { sm: 4, md: 0, lg: FOLDER_SPAN_LG } }) {
              SkeletonPane({ title: $r('app.string.pane_folders'), note: $r('app.string.pane_folders_note') })
            }
          }
          // 中栏：聚合收件箱（LazyForEach + 核心分页，06 §3.3——骨架为占位）
          GridCol({ span: { sm: LIST_SPAN_SM, md: LIST_SPAN_MD, lg: LIST_SPAN_LG } }) {
            SkeletonPane({ title: $r('app.string.pane_list'), note: $r('app.string.skeleton_note') })
          }
          if (this.bp !== 'sm') {
            // 右栏：阅读窗格；sm 下阅读页由 NavPathStack.pushPathByName('read') 承载（06 §3.1）
            GridCol({ span: { sm: 0, md: READ_SPAN_MD, lg: READ_SPAN_LG } }) {
              SkeletonPane({ title: $r('app.string.pane_read'), note: $r('app.string.pane_read_note') })
            }
          }
        }
        .onBreakpointChange((bp: string) => {
          this.bp = bp;
        })
        .layoutWeight(1)
      }
      .width('100%')
      .height('100%')
    }
    .mode(NavigationMode.Auto) // sm 推栈；md/lg 内联渲染不受影响（06 §3.2）
    .title(this.bp === 'sm' ? $r('app.string.app_name') : undefined)
  }
}

/** 骨架占位面板（M4）：M3 W3-4 由 features/maillist 与 features/mailread 的 HAR 组件替换。 */
@ComponentV2
struct SkeletonPane {
  @Param title: ResourceStr = '';
  @Param note: ResourceStr = '';

  build() {
    Column() {
      Text(this.title)
        .fontSize(18)
        .fontWeight(FontWeight.Medium)
        .margin({ bottom: 8 })
      Text(this.note)
        .fontSize(13)
        .opacity(0.7)
    }
    .justifyContent(FlexAlign.Center)
    .width('100%')
    .height('100%')
    .padding(16)
    .backgroundColor($r('app.color.pane_background'))
    .borderRadius(12)
  }
}
