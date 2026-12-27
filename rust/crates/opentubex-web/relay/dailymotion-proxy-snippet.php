// Proxy manifest Dailymotion kecil untuk yt-uji versi web
// (disetujui Zan 28 Des 2026). Embed Dailymotion sekarang wajib
// Player ID pemilik situs dan tanpa itu menjawab 403, jadi video
// diputar native dari manifest HLS yang metadata player publik
// namai. Manifest itu hanya dijawab untuk egress yang memintanya
// dengan sidik jari browser; dari hosting ini terbukti 200
// (28 Des 2026), dari VM/Worker 403. Hanya origin
// yt-uji.nazuaf.com, hanya satu rute master per video.
if (!defined('ABSPATH')) { exit; }
add_action('rest_api_init', function () {
    register_rest_route('yt-uji/v1', '/dailymotion/(?P<id>x[0-9a-zA-Z]{1,19})', array(
        'methods' => 'GET',
        'permission_callback' => '__return_true',
        'callback' => 'nazuaf_dailymotion_master',
    ));
});

function nazuaf_dailymotion_fetch($url, $headers) {
    $answer = wp_remote_get($url, array(
        'timeout' => 15,
        'redirection' => 0,
        'limit_response_size' => 4 * 1024 * 1024,
        'headers' => $headers,
    ));
    if (is_wp_error($answer)) {
        return null;
    }
    $cookies = array();
    $raw = wp_remote_retrieve_headers($answer);
    $set = isset($raw['set-cookie']) ? $raw['set-cookie'] : array();
    if (!is_array($set)) { $set = array($set); }
    foreach ($set as $line) {
        $pair = explode(';', $line)[0];
        if (strpos($pair, '=') !== false) { $cookies[] = trim($pair); }
    }
    return array(
        'status' => (int) wp_remote_retrieve_response_code($answer),
        'body' => wp_remote_retrieve_body($answer),
        'cookies' => $cookies,
    );
}

function nazuaf_dailymotion_master($request) {
    // LiteSpeed must not cache this: a cached answer would skip the
    // origin check below and serve a stale signed manifest.
    if (!defined('DONOTCACHEPAGE')) { define('DONOTCACHEPAGE', true); }
    if ($request->get_header('origin') !== 'https://yt-uji.nazuaf.com') {
        return new WP_Error('nazuaf_dailymotion_forbidden', 'forbidden', array('status' => 403));
    }
    $ua = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';
    $id = strtolower($request['id']);
    $meta = nazuaf_dailymotion_fetch(
        'https://www.dailymotion.com/player/metadata/video/' . $id
            . '?embedder=https%3A%2F%2Fyt-uji.nazuaf.com%2F',
        array(
            'User-Agent' => $ua,
            'Referer' => 'https://www.dailymotion.com/',
            'Accept' => 'application/json',
        )
    );
    $data = $meta ? json_decode($meta['body'], true) : null;
    $manifest = isset($data['qualities']['auto'][0]['url'])
        ? $data['qualities']['auto'][0]['url'] : '';
    if ($manifest === '' || parse_url($manifest, PHP_URL_HOST) !== 'cdndirector.dailymotion.com') {
        return new WP_Error('nazuaf_dailymotion_no_stream', 'no stream', array('status' => 404));
    }
    $headers = array(
        'User-Agent' => $ua,
        'Referer' => 'https://geo.dailymotion.com/',
        'Origin' => 'https://geo.dailymotion.com',
    );
    if (!empty($meta['cookies'])) {
        $headers['Cookie'] = implode('; ', $meta['cookies']);
    }
    $master = nazuaf_dailymotion_fetch($manifest, $headers);
    if (!$master || $master['status'] !== 200 || strpos($master['body'], '#EXTM3U') !== 0) {
        return new WP_Error('nazuaf_dailymotion_upstream', 'manifest failed', array('status' => 502));
    }
    // Variant and audio playlists live on dmcdn without CORS
    // headers, so they ride the same-origin stream relay, which
    // rewrites their segment names the same way.
    // No backslashes in the pattern: snippet storage strips them.
    $body = preg_replace_callback(
        '#https://[a-z0-9.-]+[.]dmcdn[.]net/[^"[:space:]]+#',
        function ($match) {
            return 'https://yt-uji.nazuaf.com/dailymotion-stream?url='
                . rawurlencode($match[0]);
        },
        $master['body']
    );
    header('Content-Type: application/vnd.apple.mpegurl');
    header('Access-Control-Allow-Origin: https://yt-uji.nazuaf.com');
    header('Vary: Origin');
    header('Cache-Control: no-store');
    echo $body;
    exit;
}
