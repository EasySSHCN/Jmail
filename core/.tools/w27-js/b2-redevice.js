// b2-redevice — 读原 deviceId、造 26 位新 ULID、写回、刷新页面
(() => {
  const CROCK = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
  let id = '';
  const buf = new Uint8Array(26);
  crypto.getRandomValues(buf);
  for (let i = 0; i < 26; i++) id += CROCK[buf[i] % 32];
  const old = localStorage.getItem('jmail.deviceId');
  localStorage.setItem('jmail.deviceId', id);
  setTimeout(() => location.reload(), 50);
  return JSON.stringify({ oldId: old, newId: id });
})()
