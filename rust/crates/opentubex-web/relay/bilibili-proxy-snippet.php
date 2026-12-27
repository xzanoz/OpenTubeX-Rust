if (!defined('ABSPATH')) { exit; }
// Proxy Bilibili kecil untuk yt-uji versi web (disetujui Zan 27 Des 2026).
// Relay Cloudflare Worker diban Bilibili (412), jadi GET diteruskan dari
// hosting ini tanpa Origin asing, seperti proxy shell Tauri. Hanya origin
// yt-uji.nazuaf.com, hanya host+path yang memang dipakai aplikasi.
add_action('rest_api_init', function () {
    register_rest_route('yt-uji/v1', '/bilibili/(?P<host>[a-z.]+)/(?P<path>.+)', array(
        'methods' => 'GET',
        'permission_callback' => '__return_true',
        'callback' => 'nazuaf_bilibili_proxy',
    ));
});

function nazuaf_bilibili_proxy($request) {
    // LiteSpeed must not cache this: a cached answer would skip the
    // origin check below and go stale for days.
    if (!defined('DONOTCACHEPAGE')) { define('DONOTCACHEPAGE', true); }
    if ($request->get_header('origin') !== 'https://yt-uji.nazuaf.com') {
        return new WP_Error('nazuaf_bilibili_forbidden', 'forbidden', array('status' => 403));
    }
    $allow = array(
        'api.bilibili.com' => array(
            '/x/web-interface/popular',
            '/x/web-interface/ranking/v2',
            '/x/web-interface/card',
            '/x/series/series',
            '/x/series/archives',
            '/x/polymer/web-space/seasons_series_list',
            '/x/space/fav/season/list',
            '/x/web-interface/view',
            '/x/player/playurl',
            '/x/player/pagelist',
        ),
        'app.bilibili.com' => array(
            '/x/v2/search',
            '/x/v2/search/type',
            '/x/v2/space',
        ),
        'api.live.bilibili.com' => array(
            '/room/v1/Room/get_status_info_by_uids',
            '/xlive/web-room/v2/index/getRoomPlayInfo',
        ),
    );
    $host = $request['host'];
    $path = '/' . $request['path'];
    if (!isset($allow[$host]) || !in_array($path, $allow[$host], true)) {
        return new WP_Error('nazuaf_bilibili_not_relayed', 'not relayed', array('status' => 404));
    }
    // Forward the raw query untouched: the app API signature is
    // computed over the exact encoded query, so re-encoding the
    // decoded parameters would break signed search/space calls.
    $pairs = array();
    foreach (explode('&', isset($_SERVER['QUERY_STRING']) ? $_SERVER['QUERY_STRING'] : '') as $pair) {
        if ($pair !== '' && explode('=', $pair, 2)[0] !== 'rest_route') {
            $pairs[] = $pair;
        }
    }
    $query = implode('&', $pairs);
    $url = 'https://' . $host . $path . ($query === '' ? '' : '?' . $query);
    $answer = wp_remote_get($url, array(
        'timeout' => 15,
        'redirection' => 0,
        'limit_response_size' => 8 * 1024 * 1024,
        'headers' => array(
            'User-Agent' => 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36',
            'Accept' => 'application/json',
            'Referer' => 'https://www.bilibili.com/',
            'Accept-Language' => 'zh-CN,zh;q=0.9,en;q=0.8',
        ),
    ));
    if (is_wp_error($answer)) {
        return new WP_Error('nazuaf_bilibili_upstream', 'bilibili proxy failed', array('status' => 502));
    }
    $status = (int) wp_remote_retrieve_response_code($answer);
    $data = json_decode(wp_remote_retrieve_body($answer), true);
    if ($data === null) {
        return new WP_Error('nazuaf_bilibili_upstream', 'bilibili returned non-JSON', array('status' => $status >= 400 ? $status : 502));
    }
    $response = new WP_REST_Response($data, $status);
    $response->header('Cache-Control', 'no-store');
    $response->header('X-LiteSpeed-Cache-Control', 'no-cache');
    return $response;
}
