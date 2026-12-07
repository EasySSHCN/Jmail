<?php
/**
 * 注册：验证码 session 校验 + 邮箱格式 filter_var + 密码≥8 位
 *      + UNIQUE 重名拒绝 + password_hash(PASSWORD_DEFAULT) 入库 → JSON
 * 速率限制：同 session（同 IP 会话）10 分钟 3 次
 */

declare(strict_types=1);

require __DIR__ . '/config.php';

try {
    if (!vip_rate_limit('reg_attempts', 3, 600)) {
        vip_fail('注册过于频繁，请 10 分钟后再试。', 429);
    }

    $in = vip_input();
    $email = strtolower(trim((string)($in['email'] ?? '')));
    $password = (string)($in['password'] ?? '');
    $captcha = strtolower(trim((string)($in['captcha'] ?? '')));

    // 验证码：session 内一次性比对
    vip_session();
    $answer = (string)($_SESSION['captcha'] ?? '');
    $_SESSION['captcha'] = '';
    if ($answer === '' || $captcha === '' || !hash_equals($answer, $captcha)) {
        vip_fail('验证码不正确或已过期，请刷新后重试。');
    }

    if ($email === '' || strlen($email) > 254 || !filter_var($email, FILTER_VALIDATE_EMAIL)) {
        vip_fail('邮箱格式不正确。');
    }
    if (strlen($password) < 8 || strlen($password) > 72) {
        vip_fail('密码至少 8 位（最长 72 位）。');
    }

    $pdo = vip_db();

    // 重名预检（预编译）
    $st = $pdo->prepare('SELECT id FROM users WHERE email = :email LIMIT 1');
    $st->execute([':email' => $email]);
    if ($st->fetch()) {
        vip_fail('该邮箱已注册，请直接登录。', 409);
    }

    $st = $pdo->prepare('INSERT INTO users (email, pass_hash, created_at, vip_level, expire_at)
                         VALUES (:email, :hash, :created, :level, NULL)');
    try {
        $st->execute([
            ':email'   => $email,
            ':hash'    => password_hash($password, PASSWORD_DEFAULT),
            ':created' => vip_now(),
            ':level'   => 'vip',
        ]);
    } catch (PDOException $dup) {
        // 并发撞 UNIQUE 时的兜底（SQLSTATE 23000）
        if ($dup->getCode() === '23000') {
            vip_fail('该邮箱已注册，请直接登录。', 409);
        }
        throw $dup;
    }

    vip_json(true, '注册成功，请登录。');
} catch (Throwable $e) {
    error_log('[vip-register] ' . $e->getMessage());
    vip_fail('服务暂时不可用，请稍后重试。', 500);
}
