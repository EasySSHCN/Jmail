/**
 * 品牌区（DESIGN.md §4 · AGENTS.md 红线 8 · 项目负责人 2026-12-08 永久强制）：
 * 「LOGO 图标 + Jmail 字符」必须拆双元素（ArkTS 双 Text，等效 Web bw-j/bw-mail 纪律）。
 * 四色搭配经资源键双主题自动切换（等效 ColorMode 判定）：
 *   浅色：logo-light + 「J」#EF5350 红 + 「mail」正文色；
 *   暗色：logo-dark  + 「J」#FFFFFF 白 + 「mail」#EF5350 红。
 * （resources/base/element/color.json: brand_j / brand_mail ↔ resources/dark/element/color.json 同键覆盖）
 * LOGO 图标用双态切图（app.media.logo_plate，base/dark media 限定符自动切换，与 color.json 同机制）：
 * 资产 = Windows TopBar logo-plate-light/dark 同源 LOGO1/LOGO2 64px 板式（项目负责人 2026-12-10 对齐指令）。
 */

@ComponentV2
export struct BrandHeader {
  build() {
    Row({ space: 6 }) {
      Image($r('app.media.logo_plate'))
        .width(28)
        .height(28)
        .alt($r('app.media.logo_plate'))
      Text('J')
        .fontSize(18)
        .fontWeight(600)
        .fontColor($r('app.color.brand_j'))
      Text($r('app.string.brand_word_mail'))
        .fontSize(18)
        .fontWeight(600)
        .fontColor($r('app.color.brand_mail'))
    }
    .alignItems(VerticalAlign.Center)
    .height($r('app.float.mobile_top_bar_height'))
    .padding({ left: 16, right: 16 })
    .backgroundColor($r('app.color.c_surface'))
  }
}
