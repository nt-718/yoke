import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { publishDocumentationOutput } from '../lib/docs-output.mjs';
import { documentationSources } from '../lib/docs-site.mjs';

test('publishing copies pages and binary assets, overwrites edits, and removes obsolete pages', () => {
  const root = mkdtempSync(join(tmpdir(), 'yoke-docs-output-'));
  try {
    const expected = join(root, 'expected');
    const actual = join(root, 'html');
    mkdirSync(join(expected, 'media'), { recursive: true });
    writeFileSync(join(expected, 'index.html'), '<h1>Guide</h1>');
    writeFileSync(join(expected, 'media/photo.jpg'), Buffer.from([0xff, 0xd8, 0xff, 0x00]));
    publishDocumentationOutput(expected, actual);
    writeFileSync(join(actual, 'index.html'), '<h1>Unpublished edit</h1>');
    writeFileSync(join(actual, 'old.html'), '<h1>Old</h1>');
    publishDocumentationOutput(expected, actual);
    assert.equal(readFileSync(join(actual, 'index.html'), 'utf8'), '<h1>Guide</h1>');
    assert.deepEqual(readFileSync(join(actual, 'media/photo.jpg')), readFileSync(join(expected, 'media/photo.jpg')));
    assert.equal(existsSync(join(actual, 'old.html')), false);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('documentation discovery excludes the generated HTML tree from its source files', () => {
  const root = mkdtempSync(join(tmpdir(), 'yoke-docs-sources-'));
  try {
    mkdirSync(join(root, 'docs/html/source/docs'), { recursive: true });
    writeFileSync(join(root, 'docs/guide.md'), '# Current guide');
    writeFileSync(join(root, 'docs/html/source/docs/obsolete.md'), '# Old generated copy');
    assert.deepEqual(documentationSources(root), ['docs/guide.md']);
  } finally { rmSync(root, { recursive: true, force: true }); }
});
