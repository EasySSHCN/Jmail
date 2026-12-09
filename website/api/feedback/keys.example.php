<?php exit(0); ?>
{
  "_说明": "keys.example.php —— 模板文件。真实 keys.php 只存在于服务器 jmail.cn:/www/wwwroot/jmail.cn/api/feedback/keys.php，绝不入库/入发布包（脱敏门禁覆盖；.gitignore 已加 website/api/feedback/keys.php）。master 为 32 字节 base64（服务器端 random_bytes 随机生成，Web 表单经 envkey.php 公开发放，属公开混淆密钥）；token_secret 为 64 位 hex；admin_hash 为 password_hash() 产物；mail 为 HTTP 邮件 API 网关配置（后台找回/绑定邮箱验证码用，未配置则相应功能提示未开通）。mail.url 填网关 base 地址（fb_mail_send 自动补 /v1/send，POST body {to:[],subject,text}，header Authorization: Bearer <key>，20s 超时，判 HTTP<400 且响应含 ok:true）；mail.key 为网关签发的 64 位 hex key。",
  "master": "REPLACE_WITH_BASE64_OF_32_RANDOM_BYTES",
  "admin_user": "admin",
  "admin_hash": "$2y$10$REPLACE_WITH_PASSWORD_HASH",
  "token_secret": "REPLACE_WITH_64_HEX_CHARS",
  "trusted_proxies": "127.0.0.1,::1",
  "admin_email": "",
  "mail": { "url": "https://MAIL_GATEWAY_HOST/MAIL_API_BASE_PATH", "key": "REPLACE_WITH_64_HEX_MAIL_GATEWAY_KEY" }
}
