<?php
/**
 * 图形验证码（GD 生成 PNG）：4 位字符，答案存 session，一次性校验
 * 字符池去掉易混淆 0o1il；比较时统一小写
 */

declare(strict_types=1);

require __DIR__ . '/config.php';

vip_session();
$_SESSION['captcha'] = '';

$pool = 'abcdefghjkmnpqrstuvwxyz23456789';
$len = 4;
$code = '';
for ($i = 0; $i < $len; $i++) {
    $code .= $pool[random_int(0, strlen($pool) - 1)];
}
$_SESSION['captcha'] = $code;

$w = 120;
$h = 42;
$img = imagecreatetruecolor($w, $h);
$bg = imagecolorallocate($img, 245, 247, 250);
imagefilledrectangle($img, 0, 0, $w, $h, $bg);

// 干扰线
for ($i = 0; $i < 4; $i++) {
    $c = imagecolorallocate($img, random_int(120, 200), random_int(120, 200), random_int(120, 200));
    imageline($img, random_int(0, $w), random_int(0, $h), random_int(0, $w), random_int(0, $h), $c);
}
// 干扰点
for ($i = 0; $i < 120; $i++) {
    $c = imagecolorallocate($img, random_int(100, 220), random_int(100, 220), random_int(100, 220));
    imagesetpixel($img, random_int(0, $w - 1), random_int(0, $h - 1), $c);
}
// 逐字符绘制（内置字体，无外部依赖）
$x = 14;
for ($i = 0; $i < $len; $i++) {
    $c = imagecolorallocate($img, random_int(0, 100), random_int(0, 100), random_int(0, 140));
    imagestring($img, 5, $x, random_int(8, 16), strtoupper($code[$i]), $c);
    $x += 25;
}

header('Content-Type: image/png', true);
header('Cache-Control: no-store, no-cache, must-revalidate');
header('Pragma: no-cache');
imagepng($img);
imagedestroy($img);
