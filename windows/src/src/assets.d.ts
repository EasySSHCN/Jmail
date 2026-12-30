// Vite 静态资产模块声明（相关改进：LogoMark 改 <img> PNG 引用）
declare module "*.png" {
  const src: string;
  export default src;
}
