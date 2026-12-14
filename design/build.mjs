// 把 src/ 里的三份源码内联成可直接双击打开的单文件原型
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(fileURLToPath(import.meta.url));
const css = readFileSync(resolve(root, 'src/prototype.css'), 'utf8');
const body = readFileSync(resolve(root, 'src/prototype.body.html'), 'utf8');
const js = readFileSync(resolve(root, 'src/prototype.js'), 'utf8');

const out = `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>流转 · 一键流转的销售待办 — 可点击原型</title>
<meta name="description" content="流转：给销售用的 Windows 待办客户端原型。点一下完成当前步骤，自动进入下一步并重新计时。">
<style>
${css}
</style>
</head>
<body>
${body}
<script>
${js}
</script>
</body>
</html>
`;

mkdirSync(resolve(root, 'html'), { recursive: true });
writeFileSync(resolve(root, 'html/liuzhuan-prototype.html'), out, 'utf8');
const kb = (Buffer.byteLength(out, 'utf8') / 1024).toFixed(1);
console.log(`built html/liuzhuan-prototype.html (${kb} KB)`);
