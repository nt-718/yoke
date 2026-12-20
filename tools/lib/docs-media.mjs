import { readFileSync, readdirSync } from 'node:fs';
import { basename, extname, join } from 'node:path';

export function imageSize(bytes) {
  if (bytes.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])) && bytes.length >= 24) {
    return { format: 'image/png', width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
  }
  if (bytes[0] === 0xff && bytes[1] === 0xd8) {
    const frames = new Set([0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf]);
    let offset = 2;
    while (offset + 4 <= bytes.length && bytes[offset] === 0xff) {
      const marker = bytes[offset + 1];
      if (marker === 0xff) { offset++; continue; }
      offset += 2;
      const length = bytes.readUInt16BE(offset);
      if (length < 2 || offset + length > bytes.length) break;
      if (frames.has(marker) && length >= 8) return { format: 'image/jpeg', height: bytes.readUInt16BE(offset + 3), width: bytes.readUInt16BE(offset + 5) };
      offset += length;
    }
  }
  throw new Error('Unrecognized or truncated screenshot image');
}

export function validateScreenshotManifest(root) {
  const directory = join(root, 'docs/screenshots');
  const manifest = JSON.parse(readFileSync(join(directory, 'manifest.json'), 'utf8'));
  const failures = [];
  const files = readdirSync(directory).filter((file) => /\.(png|jpe?g)$/i.test(file));
  for (const file of files) if (!manifest[file]) failures.push(file + ': missing capture metadata');
  for (const [file, info] of Object.entries(manifest)) {
    try {
      if (basename(file) !== file) throw new Error('screenshot path must be a filename');
      if (!/^\d{4}-\d{2}-\d{2}$/.test(info.date) || info.mode !== 'demo') throw new Error('capture date and demo mode are required');
      if (!info.title?.ja || !info.title?.en) throw new Error('Japanese and English captions are required');
      const actual = imageSize(readFileSync(join(directory, file)));
      if (actual.width !== info.width || actual.height !== info.height || actual.format !== info.format) throw new Error('dimensions or format differ from capture metadata');
      if ((actual.format === 'image/png') !== (extname(file).toLowerCase() === '.png')) throw new Error('filename extension differs from actual image format');
    } catch (error) { failures.push(file + ': ' + error.message); }
  }
  return { count: files.length, failures };
}
