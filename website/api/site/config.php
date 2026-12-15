<?php
/**
 * GET /api/site/config.php —— 站点级可配置项只读出口（site-layout-b · 2026-12-15）
 *
 * 用途：页脚 ICP 备案号配置化渲染。配置文件放 webroot 之外，与 download-secret
 * 同一安全位（open_basedir 白名单内、HTTP 不可直接访问）：
 *
 *   /www/wwwroot/jmail-data/site-config.json
 *
 * schema（全部可选，缺省即安全默认值）：
 *   {
 *     "icp": {
 *       "enabled": false,            // true 才渲染备案号
 *       "text": ""                   // 备案号文本，如 "京ICP备XXXXXXXX号-X"（占位纪律：仓库内不写真实备案号）
 *     }
 *   }
 *
 * 行为：
 *   - 配置文件不存在 / JSON 损坏 / 字段非法 → 输出安全默认 {ok:true, icp:{enabled:false,text:""}}（前端保持占位）；
 *   - text 只允许纯文本：strip_tags + 去控制字符 + 上限 100 字符；
 *   - 只读，无任何写入口；同源默认（不加 CORS 头）；Cache-Control: no-store 便于改配置即时生效。
 * 与前端约定：assets/site.js initIcpSlot() 消费 {ok, icp:{enabled,text}}。
 */

define('SITE_DATA_DIR', '/www/wwwroot/jmail-data');   // webroot 之外，与 api/download DL_DATA_DIR 同位
define('SITE_CONFIG', SITE_DATA_DIR . '/site-config.json');

function sc_json_out($obj) {
  header('Content-Type: application/json; charset=utf-8');
  header('Cache-Control: no-store');
  echo json_encode($obj, JSON_UNESCAPED_UNICODE);
  exit;
}

function sc_clean_text($v) {
  $s = strip_tags((string)$v);
  $s = preg_replace('/[\x00-\x1F\x7F]/u', '', $s);
  $s = trim($s);
  if (function_exists('mb_substr')) $s = mb_substr($s, 0, 100, 'UTF-8');
  else $s = substr($s, 0, 100);
  return $s;
}

$icp = ['enabled' => false, 'text' => ''];

$raw = @file_get_contents(SITE_CONFIG);
if (is_string($raw) && $raw !== '') {
  $cfg = json_decode($raw, true);
  if (is_array($cfg) && isset($cfg['icp']) && is_array($cfg['icp'])) {
    $icp['enabled'] = !empty($cfg['icp']['enabled']);
    $icp['text']    = sc_clean_text($cfg['icp']['text'] ?? '');
    if ($icp['text'] === '') $icp['enabled'] = false;   // 有开关无文本 = 不渲染
  }
}

sc_json_out(['ok' => true, 'icp' => $icp]);
