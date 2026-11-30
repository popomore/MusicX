// Single-file MyGo source. A fresh VM is created for every host operation.
const PAGE_SIZE = 50;
const MAX_ITEMS = 10000;

function failure(message, code) {
  const error = new Error(host.t(message));
  error.subsonicCode = code;
  return error;
}

function configuration() {
  const value = String(host.setting('server')).trim();
  let server;
  try { server = new URL(value); } catch { throw failure('Enter a valid server URL.'); }
  if (!['https:', 'http:'].includes(server.protocol) || !server.hostname ||
      server.username || server.password || server.search || server.hash) {
    throw failure('Enter a valid server URL.');
  }
  server.pathname = server.pathname.replace(/\/+$/, '').replace(/\/rest$/, '');
  const config = {
    server: server.toString().replace(/\/+$/, ''),
    username: String(host.setting('username')).trim(),
    password: String(host.setting('password')),
    apiKey: String(host.setting('apiKey')).trim(),
    authMethod: String(host.setting('authMethod') || 'token'),
  };
  if (!['token', 'password'].includes(config.authMethod)) {
    throw failure('Choose a supported authentication method.');
  }
  if (!config.apiKey && (!config.username || !config.password)) {
    throw failure('Enter a username and password, or an API key.');
  }
  config.signature = host.crypto.md5(JSON.stringify(config));
  return config;
}

function endpoint(config, method, params = {}, authenticated = true) {
  const url = new URL(`${config.server}/rest/${method}.view`);
  const query = url.searchParams;
  // OpenSubsonic servers are only required to implement the 1.14.0 baseline.
  // All base endpoints used here predate it; newer features are negotiated.
  query.set('v', '1.14.0');
  query.set('c', 'MusicX');
  query.set('f', 'json');
  for (const [key, value] of Object.entries(params)) {
    if (value != null) query.set(key, String(value));
  }
  if (authenticated) {
    if (config.apiKey) {
      // OpenSubsonic explicitly forbids sending u with apiKey.
      query.set('apiKey', config.apiKey);
    } else {
      query.set('u', config.username);
      if (config.authMethod === 'password') {
        const bytes = new TextEncoder().encode(config.password);
        query.set('p', 'enc:' + Array.from(bytes, b => b.toString(16).padStart(2, '0')).join(''));
      } else {
        // Salt is public; uniqueness is sufficient, it is not an encryption key.
        const salt = Date.now().toString(36) + Math.random().toString(36).slice(2, 14);
        query.set('s', salt);
        query.set('t', host.crypto.md5(config.password + salt));
      }
    }
  }
  return url.toString();
}

async function request(config, method, params = {}, authenticated = true) {
  let response;
  try { response = await fetch(endpoint(config, method, params, authenticated)); }
  catch { throw failure('Could not reach the music server.'); }
  if (!response.ok) throw failure('The music server rejected the request.', response.status);
  let envelope;
  try { envelope = (await response.json())['subsonic-response']; }
  catch { throw failure('The server returned an invalid Subsonic response.'); }
  if (!envelope || !['ok', 'failed'].includes(envelope.status)) {
    throw failure('The server returned an invalid Subsonic response.');
  }
  if (envelope.status === 'failed') {
    const code = Number(envelope.error?.code);
    const message = [40, 44].includes(code) ? 'The username, password, or API key is incorrect.'
      : [41, 42].includes(code) ? 'This authentication method is not supported by the server.'
      : code === 50 ? 'This account does not have permission for this operation.'
      : 'The music server rejected the request.';
    // Server error strings may contain request URLs and credentials.
    throw failure(message, code);
  }
  return envelope;
}

async function extensions(config) {
  const saved = host.storage.get('capabilities');
  if (saved?.signature === config.signature && Date.now() - saved.checkedAt < 3600000) {
    return saved.extensions;
  }
  let list;
  try {
    const result = await request(config, 'getOpenSubsonicExtensions', {}, false);
    list = Array.isArray(result.openSubsonicExtensions) ? result.openSubsonicExtensions : [];
  } catch (error) {
    const missing = [0, 70, 404, 405].includes(error.subsonicCode);
    const legacyAuth = !config.apiKey && [10, 40, 401, 403].includes(error.subsonicCode);
    if (!missing && !legacyAuth) throw error;
    list = []; // Legacy Subsonic servers need not implement capability discovery.
  }
  host.storage.set('capabilities', { signature: config.signature, checkedAt: Date.now(), extensions: list });
  return list;
}

async function authenticatedConfig() {
  const config = configuration();
  if (config.apiKey && !(await extensions(config)).some(e =>
    e.name === 'apiKeyAuthentication' && e.versions?.includes(1))) {
    throw failure('This server does not advertise API key authentication.');
  }
  return config;
}

async function api(method, params = {}) {
  return request(await authenticatedConfig(), method, params);
}

function rows(value) { return Array.isArray(value) ? value : []; }
function invalidIdentity() {
  const error = failure('The server returned an invalid item identifier.');
  error.invalidItemId = true;
  return error;
}
function identity(value) {
  if (value == null || String(value).length === 0 || String(value).length > 512) {
    throw invalidIdentity();
  }
  return String(value);
}
function scopedId(value) {
  // Server-local IDs are opaque. Include the full base path, since two servers
  // can share an origin, and keep credentials out of the persisted identity.
  const id = 'os:' + JSON.stringify([configuration().server, identity(value)]);
  // MusicX bounds track IDs in UTF-8 bytes, including the server and JSON escapes.
  if (new TextEncoder().encode(id).length > 512) throw invalidIdentity();
  return id;
}
function catalogItems(items, convert) {
  return rows(items).flatMap(item => {
    try { return [convert(item)]; }
    catch (error) {
      if (!error.invalidItemId) throw error;
      return []; // One unusable ID must not hide the rest of a catalog page.
    }
  });
}
function referenceId(value) {
  if (value == null) return '';
  try { return scopedId(value); }
  catch (error) {
    if (!error.invalidItemId) throw error;
    return ''; // Keep display metadata when a related item cannot be addressed.
  }
}
function serverId(value) {
  let parts;
  try { parts = JSON.parse(String(value).slice(3)); } catch { /* invalid identity */ }
  if (!String(value).startsWith('os:') || !Array.isArray(parts) || parts.length !== 2 ||
      parts[0] !== configuration().server || typeof parts[1] !== 'string') {
    throw failure('This item belongs to a different server. Add it again from the current library.');
  }
  return identity(parts[1]);
}
function offsetValue(offset = 0) {
  if (!Number.isSafeInteger(offset) || offset < 0 || offset > 1000000) {
    throw failure('Invalid page offset.');
  }
  return offset;
}
function cover(id) {
  return id == null ? undefined : endpoint(configuration(), 'getCoverArt', { id, size: 600 }, false);
}
function artists(item) {
  return rows(item.artists).length ? item.artists.map(a => ({ id: referenceId(a.id), name: a.name || '' }))
    : item.artist ? [{ id: referenceId(item.artistId), name: item.artist }] : [];
}
function track(item) {
  return {
    id: scopedId(item.id), name: item.title || item.name || identity(item.id),
    artists: artists(item), duration: Math.max(0, Number(item.duration) || 0) * 1000,
    album: item.albumId == null ? undefined : { id: referenceId(item.albumId), name: item.album || '' },
    imageUrl: cover(item.coverArt),
  };
}
function albumItem(item) {
  return { id: scopedId(item.id), name: item.name || item.title || identity(item.id),
    artists: artists(item), imageUrl: cover(item.coverArt), trackCount: item.songCount,
    releaseDate: item.originalReleaseDate?.year ? String(item.originalReleaseDate.year)
      : item.year ? String(item.year) : undefined };
}
function artistItem(item) {
  return { id: scopedId(item.id), name: item.name || identity(item.id), imageUrl: cover(item.coverArt) };
}
function playlistItem(item) {
  return { id: scopedId(item.id), name: item.name || identity(item.id),
    trackCount: item.songCount, imageUrl: cover(item.coverArt), description: item.comment };
}

export function setSetting() {
  host.storage.remove('capabilities');
}

export async function account() {
  if (!host.setting('server') || (!host.setting('apiKey') &&
      (!host.setting('username') || !host.setting('password')))) return null;
  const config = await authenticatedConfig();
  await request(config, 'ping');
  await extensions(config);
  return { id: config.username || 'api-key', name: config.apiKey ? host.t('API key account') : config.username };
}

export async function search({ query, kind = 'tracks', offset = 0 }) {
  offset = offsetValue(offset);
  if (kind === 'playlists') {
    const matches = (await playlists()).filter(p => p.name.toLocaleLowerCase().includes(query.toLocaleLowerCase()));
    return { playlists: matches.slice(offset, offset + PAGE_SIZE), more: matches.length > offset + PAGE_SIZE };
  }
  if (kind === 'shows') return { shows: [], more: false };
  const field = { tracks: 'song', albums: 'album', artists: 'artist' }[kind];
  if (!field) throw failure('This search type is not supported.');
  const params = { query, songCount: 0, albumCount: 0, artistCount: 0 };
  params[`${field}Count`] = PAGE_SIZE + 1;
  params[`${field}Offset`] = offset;
  const result = (await api('search3', params)).searchResult3;
  const items = rows(result?.[field]);
  const convert = { tracks: track, albums: albumItem, artists: artistItem }[kind];
  return { [kind]: catalogItems(items.slice(0, PAGE_SIZE), convert), more: items.length > PAGE_SIZE };
}

export async function album({ id }) {
  const result = (await api('getAlbum', { id: serverId(id) })).album;
  if (!result) throw failure('The server returned an invalid Subsonic response.');
  return { album: albumItem(result), tracks: catalogItems(result.song, track) };
}

export async function artist({ id }) {
  const result = (await api('getArtist', { id: serverId(id) })).artist;
  if (!result) throw failure('The server returned an invalid Subsonic response.');
  return { ...artistItem(result), albums: catalogItems(result.album, albumItem), tracks: [] };
}

export async function playlists() {
  return catalogItems((await api('getPlaylists')).playlists?.playlist, playlistItem);
}

export async function playlist({ id }) {
  const result = (await api('getPlaylist', { id: serverId(id) })).playlist;
  if (!result) throw failure('The server returned an invalid Subsonic response.');
  const entries = rows(result.entry);
  // Never present an incomplete snapshot as an importable full playlist.
  if (!Number.isSafeInteger(result.songCount) || result.songCount < 0 ||
      result.songCount > MAX_ITEMS || result.songCount !== entries.length) {
    throw failure('The playlist is incomplete or exceeds 10,000 tracks.');
  }
  // Imports must remain complete: reject an unrepresentable track, never skip it.
  return { ...playlistItem(result), tracks: entries.map(track) };
}

export async function liked({ offset = 0 } = {}) {
  offset = offsetValue(offset);
  const songs = rows((await api('getStarred2')).starred2?.song);
  if (songs.length > MAX_ITEMS) throw failure('The collection exceeds 10,000 tracks.');
  // The host imports all pages; propagate invalid IDs instead of a partial copy.
  return { tracks: songs.slice(offset, offset + PAGE_SIZE).map(track), more: songs.length > offset + PAGE_SIZE };
}

export async function browse({ page = 'library' }) {
  if (page === 'library') return { title: host.t('Library'), links: [
    { title: host.t('Recently added'), page: 'newest:0' },
    { title: host.t('Albums'), page: 'albums:0' },
    { title: host.t('Artists'), page: 'artists:0' },
  ], playlists: await playlists() };
  const match = /^(newest|albums|artists):(\d+)$/.exec(page);
  if (!match) throw failure('Unknown library page.');
  const [, kind, value] = match;
  const offset = offsetValue(Number(value));
  let items;
  if (kind === 'artists') {
    const result = await api('getArtists');
    items = rows(result.artists?.index).flatMap(index => rows(index.artist));
  } else {
    items = rows((await api('getAlbumList2', {
      type: kind === 'newest' ? 'newest' : 'alphabeticalByName', size: PAGE_SIZE + 1, offset,
    })).albumList2?.album);
  }
  const selected = kind === 'artists' ? items.slice(offset, offset + PAGE_SIZE) : items.slice(0, PAGE_SIZE);
  const more = kind === 'artists' ? items.length > offset + PAGE_SIZE : items.length > PAGE_SIZE;
  return { title: host.t(kind === 'artists' ? 'Artists' : kind === 'newest' ? 'Recently added' : 'Albums'),
    [kind === 'artists' ? 'artists' : 'albums']: catalogItems(selected, kind === 'artists' ? artistItem : albumItem),
    links: more ? [{ title: host.t('Next page'), page: `${kind}:${offset + PAGE_SIZE}` }] : [] };
}

export async function stream({ id, quality = 'lossless' }) {
  id = serverId(id); // Reject stale server IDs before any discovery or media I/O.
  const config = await authenticatedConfig();
  const song = (await request(config, 'getSong', { id: identity(id) })).song;
  if (!song) throw failure('The server returned an invalid Subsonic response.');
  const bitrate = { standard: 128, higher: 192, high: 320 }[quality];
  const params = bitrate ? { id, format: 'mp3', maxBitRate: bitrate } : { id, format: 'raw' };
  return {
    url: endpoint(config, 'stream', params),
    // Keep the authenticated URL in the host's proxy, including for HTTPS.
    headers: { Accept: 'audio/*' },
    type: bitrate ? 'mp3' : song.suffix,
    // A bitrate cap is a request, not evidence of the encoded stream's bitrate.
    bitRate: bitrate ? undefined : song.bitRate,
    sampleRate: bitrate ? undefined : song.samplingRate,
    bitDepth: bitrate ? undefined : song.bitDepth,
    gain: song.replayGain?.trackGain, peak: song.replayGain?.trackPeak,
  };
}

// Opt-in MusicX resolver: only the unauthenticated cover identity is persisted.
export async function artwork({ url }) {
  const config = await authenticatedConfig();
  const supplied = new URL(url);
  const expected = new URL(endpoint(config, 'getCoverArt', {}, false));
  if (supplied.origin !== expected.origin || supplied.pathname !== expected.pathname ||
      supplied.username || supplied.password || !supplied.searchParams.get('id')) {
    throw failure('Invalid cover artwork URL.');
  }
  return { url: endpoint(config, 'getCoverArt', { id: supplied.searchParams.get('id'), size: 600 }) };
}

export async function lyrics({ id }) {
  id = serverId(id);
  const config = await authenticatedConfig();
  const capabilities = await extensions(config);
  const supported = capabilities.some(e => e.name === 'songLyrics' && e.versions?.includes(1));
  if (supported) {
    try {
      const result = await request(config, 'getLyricsBySongId', { id: identity(id) });
      const candidates = rows(result.lyricsList?.structuredLyrics);
      const selected = candidates.find(l => l.synced && rows(l.line).length) || candidates.find(l => rows(l.line).length);
      if (selected) {
        if (!selected.synced) return { lrc: rows(selected.line).map(l => l.value || '').join('\n') };
        const offset = Number(selected.offset) || 0;
        return { lines: rows(selected.line).filter(l => Number.isFinite(l.start)).map(l => ({
          start: Math.max(0, Math.round(l.start - offset)), text: l.value || '',
        })) };
      }
    } catch (error) {
      if (![0, 70, 404, 405].includes(error.subsonicCode)) throw error;
    }
  }
  const song = (await request(config, 'getSong', { id: identity(id) })).song;
  if (!song) return { lrc: '' };
  const result = await request(config, 'getLyrics', { artist: song.artist || '', title: song.title || '' });
  return { lrc: result.lyrics?.value || '' };
}
