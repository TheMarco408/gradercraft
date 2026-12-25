/**
 * Writes `latest.json`, the small file an installed GraderCraft reads to learn
 * whether there is a newer version, where to download it and how to check it.
 * The Installers workflow runs this and puts the result on the release, next
 * to the files it names.
 *
 *   node packaging/update-manifest.mjs <folder> <version>   check and write
 *   node packaging/update-manifest.mjs --check-key          check the public key
 *
 * Each update file has a signature (`.sig`) made with the maintainer's private
 * key. The installed app checks it with the public key in
 * `apps/desktop/tauri.conf.json` and refuses a file that does not match. The
 * same check is made here, so that a wrong key or a changed file stops the
 * release instead of breaking everyone's updates.
 *
 * `--config <file>` reads the public key from another file, for trying the
 * script out.
 *
 * The signatures use the "minisign" format, wrapped once more in base64 (a way
 * of writing bytes as text). The signing method is Ed25519.
 */
import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';

const releases = 'https://github.com/TheMarco408/gradercraft/releases';
const macFile = 'GraderCraft-Mac.app.tar.gz';
const windowsFile = 'GraderCraft-Windows-Setup.exe';

/** The file each kind of computer updates from. Both Mac chips share one. */
const platforms = {
  'darwin-aarch64': macFile,
  'darwin-x86_64': macFile,
  'windows-x86_64': windowsFile,
};

/** Unwraps the outer base64 of a key or signature into its lines. */
function lines(wrapped) {
  return Buffer.from(wrapped, 'base64').toString('utf8').split(/\r?\n/);
}

/**
 * Reads the public key as `tauri signer generate` writes it. Returns the key's
 * ID (which signatures repeat) and the key itself. The value is never printed:
 * someone may have pasted the private key there by mistake.
 */
function readPublicKey(configFile) {
  const config = JSON.parse(readFileSync(configFile, 'utf8'));
  const wrapped = config.plugins?.updater?.pubkey;
  if (!wrapped) {
    throw new Error(
      `plugins.updater.pubkey in ${configFile} is empty. Put the public key there (the .key.pub file).`
    );
  }
  const [comment = '', encoded = ''] = lines(wrapped);
  const bytes = Buffer.from(encoded, 'base64');
  // Two bytes naming the method, eight for the key's ID, 32 for the key.
  if (
    !comment.includes('public key') ||
    bytes.length !== 42 ||
    bytes.toString('latin1', 0, 2) !== 'Ed'
  ) {
    throw new Error(
      `plugins.updater.pubkey in ${configFile} is not a public key. Use the content of the .key.pub file, never the private key.`
    );
  }
  const key = createPublicKey({
    format: 'jwk',
    key: {
      kty: 'OKP',
      crv: 'Ed25519',
      x: bytes.subarray(10).toString('base64url'),
    },
  });
  return { id: bytes.subarray(2, 10), key };
}

/**
 * Checks that `signature` (the content of a .sig file) was made for `data` with
 * the private half of `publicKey`, for this version. Throws when not.
 */
function checkSignature(name, data, signature, publicKey, version) {
  const [, encoded = '', trusted = '', overall = ''] = lines(signature);
  const bytes = Buffer.from(encoded, 'base64');
  const comment = trusted.replace(/^trusted comment: /, '');
  const method = bytes.toString('latin1', 0, 2);
  if (
    bytes.length !== 74 ||
    !['ED', 'Ed'].includes(method) ||
    comment === trusted
  ) {
    throw new Error(`${name}.sig is not a signature.`);
  }
  if (!bytes.subarray(2, 10).equals(publicKey.id)) {
    throw new Error(
      `${name} was signed with another key than the one whose public half is in tauri.conf.json.`
    );
  }
  const fileSignature = bytes.subarray(10);
  // "ED" signs a short fingerprint (BLAKE2b-512) of the file, "Ed" the file itself.
  const signed =
    method === 'ED' ? createHash('blake2b512').update(data).digest() : data;
  if (!verify(null, signed, publicKey.key, fileSignature)) {
    throw new Error(
      `The signature does not match ${name}: it changed after it was signed.`
    );
  }
  // A second signature protects the comment, which names the version.
  const protectedText = Buffer.concat([fileSignature, Buffer.from(comment)]);
  if (
    !verify(null, protectedText, publicKey.key, Buffer.from(overall, 'base64'))
  ) {
    throw new Error(
      `The comment in ${name}.sig was changed after it was signed.`
    );
  }
  // An app may refuse an update whose announced version differs from the signed one.
  if (!comment.split('\t').includes(`version:${version}`)) {
    throw new Error(`${name} was not signed as version ${version}.`);
  }
}

/** Reads a file of the release, refusing a missing or empty one. */
function readReleaseFile(folder, name) {
  let data;
  try {
    data = readFileSync(path.join(folder, name));
  } catch {
    throw new Error(`${name} is missing from ${folder}.`);
  }
  if (data.length === 0) throw new Error(`${name} is empty.`);
  return data;
}

/** Checks every update file in `folder` and returns the content of latest.json. */
function manifest(folder, version, publicKey) {
  // Only plain versions such as 1.2.3: anything else, a beta for example, would
  // be offered to every teacher once published.
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)) {
    throw new Error(`"${version}" is not a version such as 1.2.3.`);
  }
  const entries = Object.entries(platforms).map(([platform, name]) => {
    const signature = readReleaseFile(folder, `${name}.sig`)
      .toString('utf8')
      .trim();
    if (!signature) throw new Error(`${name}.sig is empty.`);
    checkSignature(
      name,
      readReleaseFile(folder, name),
      signature,
      publicKey,
      version
    );
    // The address of this version's own release, so that the file and its
    // signature still belong together after a newer release is published.
    return [
      platform,
      { signature, url: `${releases}/download/v${version}/${name}` },
    ];
  });
  return {
    version,
    notes: `See what changed: ${releases}/tag/v${version}`,
    // The date format RFC 3339, for example 2027-01-31T12:00:00.000Z.
    pub_date: new Date().toISOString(),
    platforms: Object.fromEntries(entries),
  };
}

try {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { 'check-key': { type: 'boolean' }, config: { type: 'string' } },
  });
  const configFile =
    values.config ??
    path.resolve(import.meta.dirname, '..', 'apps/desktop/tauri.conf.json');
  const publicKey = readPublicKey(configFile);
  if (values['check-key']) {
    console.log('The public key for updates is in place.');
  } else {
    const [folder, version] = positionals;
    if (!folder || !version) {
      throw new Error(
        'Usage: node packaging/update-manifest.mjs <folder> <version>'
      );
    }
    const content = manifest(folder, version, publicKey);
    const output = path.join(folder, 'latest.json');
    writeFileSync(output, `${JSON.stringify(content, null, 2)}\n`);
    console.log(`Every signature matches. Wrote ${output}.`);
  }
} catch (error) {
  // "::error::" makes GitHub Actions show the message on the run's summary.
  console.error(`::error::${error.message}`);
  process.exitCode = 1;
}
