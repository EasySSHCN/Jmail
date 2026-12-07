// Vite 静态资产模块声明（R-20261204-005：LogoMark 改 <img> PNG 引用）
declare module "*.png" {
  const src: string;
  export default src;
}
