import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, posix } from 'node:path';

function outputFiles(directory) {
  if (!existsSync(directory)) return [];
  if (!lstatSync(directory).isDirectory() || lstatSync(directory).isSymbolicLink()) throw new Error('Documentation output must be a regular directory');
  const files = [];
  const scan = (prefix) => {
    for (const entry of readdirSync(join(directory, prefix), { withFileTypes: true })) {
      const path = posix.join(prefix, entry.name);
      if (entry.isDirectory()) scan(path);
      else if (entry.isFile()) files.push(path);
      else throw new Error('Documentation output contains a non-regular file: ' + path);
    }
  };
  scan('');
  return files.sort();
}

export function documentationOutputDifferences(expected, actual) {
  const expectedFiles = new Set(outputFiles(expected));
  const actualFiles = new Set(outputFiles(actual));
  const differences = [];
  for (const path of expectedFiles) {
    if (!actualFiles.has(path)) differences.push('Missing: ' + path);
    else if (!readFileSync(join(expected, path)).equals(readFileSync(join(actual, path)))) differences.push('Changed: ' + path);
  }
  for (const path of actualFiles) if (!expectedFiles.has(path)) differences.push('Obsolete: ' + path);
  return differences;
}

// This directory contains generated documentation only. Remove obsolete files,
// without recursively deleting the destination or following symbolic links.
export function publishDocumentationOutput(expected, actual) {
  const expectedFiles = new Set(outputFiles(expected));
  const actualFiles = outputFiles(actual);
  for (const path of expectedFiles) {
    const target = join(actual, path);
    const content = readFileSync(join(expected, path));
    if (existsSync(target) && readFileSync(target).equals(content)) continue;
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, content);
  }
  for (const path of actualFiles) if (!expectedFiles.has(path)) rmSync(join(actual, path));
  return expectedFiles.size;
}
