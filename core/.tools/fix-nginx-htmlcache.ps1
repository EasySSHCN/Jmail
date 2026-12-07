# fix-nginx-htmlcache.ps1 —— 恢复 jmail.cn.conf 并安全注入 HTML no-cache（文件上传方式，零转义风险）
$ErrorActionPreference = 'Stop'
$key = 'P:\Program Files (x86)\EasySSH\keys\id_ed25519_easyssh'
$host_ = 'root@198.2.231.95'
$conf = '/www/server/panel/vhost/nginx/jmail.cn.conf'
$snippet = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\core\.tools\html-nocache.snippet'

function Invoke-SshCmd([string]$cmd) {
  $out = & ssh.exe -i $key -o StrictHostKeyChecking=accept-new $host_ $cmd 2>&1
  Write-Output $out
  return $LASTEXITCODE
}

# ① 恢复备份（损坏 conf → 修复前备份）
Write-Output '=== ① 恢复备份 ==='
Invoke-SshCmd "cp $CONF.bak-htmlcache-20261205 $CONF && echo RESTORED" | Out-Null
$code = Invoke-SshCmd "nginx -t 2>&1 | tail -1"
Write-Output "恢复后 nginx -t: $code"

# ② 上传片段
Write-Output '=== ② 上传片段 ==='
& scp.exe -i $key -o StrictHostKeyChecking=accept-new $snippet "${host_}:/tmp/html-nocache.snippet" 2>&1 | Out-Null
Write-Output ("scp exit=" + $LASTEXITCODE)

# ③ 注入：server_name 行后插入片段内容（python 免转义）
Write-Output '=== ③ python 注入 ==='
$inject = "python3 -c `"import io;lines=open('$CONF').readlines();snip=open('/tmp/html-nocache.snippet').read().splitlines();out=[];[ (out.append(l), [out.append('    '+s) for s in snip]) if 'server_name' in l and 'listen' not in l and not any('server_name' in x for x in out) else out.append(l) for l in lines];open('$CONF','w').writelines(out);print('injected')`""
Invoke-SshCmd $inject

# ④ nginx -t → reload
Write-Output '=== ④ nginx -t + reload ==='
$code = Invoke-SshCmd "nginx -t 2>&1 | tail -1"
if ("$code" -match 'successful|syntax is ok') {
  Invoke-SshCmd "nginx -s reload && echo RELOAD_OK"
} else {
  Write-Output '✗ nginx -t 失败——回滚备份'
  Invoke-SshCmd "cp $CONF.bak-htmlcache-20261205 $CONF && nginx -t 2>&1 | tail -1 && nginx -s reload && echo ROLLBACK_OK"
}
