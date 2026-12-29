"""Simulate a drag on a private X server and answer Pi locally with an SSE fixture."""
import os, json, http.server, time, threading, ctypes as ct, pathlib
d = pathlib.Path(os.environ['SHIYE_SHOTS'])
assert os.environ['DISPLAY'] == os.environ['SHIYE_ISOLATED_DISPLAY']

def drag():
    xlib = ct.CDLL('libX11.so.6')
    xt = ct.CDLL('libXtst.so.6')
    xlib.XOpenDisplay.restype = ct.c_void_p
    disp = ct.c_void_p(xlib.XOpenDisplay(None))
    if not disp:
        raise RuntimeError('X11 unavailable')
    while not (d / 'drag').exists():
        time.sleep(0.05)
    x, y = map(int, (d / 'drag').read_text().split())

    def move(px):
        xt.XTestFakeMotionEvent(disp, -1, px, y, 0)
        xlib.XSync(disp, False)
        time.sleep(0.045)
    move(x)
    xt.XTestFakeButtonEvent(disp, 1, 1, 0)
    for i in range(1, 11):
        move(x + i * 26)
    xt.XTestFakeButtonEvent(disp, 1, 0, 0)
    xlib.XSync(disp, False)

class API(http.server.BaseHTTPRequestHandler):

    def do_POST(self):
        req = json.loads(self.rfile.read(int(self.headers['Content-length'])))
        text = str(req['messages'][-1]['content'])
        assert '你是拾页的阅读助手' not in str(req)
        assert '请根据本次提问' not in text
        assert req['model'] == 'model-b'
        assert '其他段落保持私密' not in text
        if '再举一例' in text:
            assert '为什么改变括号' in text
        if '出错测试' in text:
            self.send_response(400)
            self.send_header('Content-Type', 'application/json')
            self.end_headers()
            self.wfile.write(json.dumps({'error': {'message': '模拟失败', 'type': 'invalid_request_error'}}).encode())
            return
        if '取消测试' in text:
            time.sleep(1)
            return
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        answer = ['矩阵乘法满足**结合律**，改变括号不改变结果，但会改变中间矩阵的大小。\n\n', '先算 $AB$，需要 $1500+3000=4500$ 次乘法。先算 $BC$ 需要 $27000$ 次。']
        if '复习要点' in text:
            answer = ['[{"id":0,"text":"**矩阵连乘**\\n\\n改变括号可以减少乘法次数。先比较中间矩阵的大小。"}]']
        for part in [dict(role='assistant')] + [dict(content=x) for x in answer] + [{}]:
            v = {'id': 'chatcmpl-1', 'model': req['model'], 'created': int(time.time()), 'object': 'chat.completion.chunk', 'choices': [dict(index=0, delta=part, finish_reason=None if part else 'stop')]}
            self.wfile.write(('data: ' + json.dumps(v) + '\n\n').encode())
            self.wfile.flush()
            if '流式保留测试' in text and 'content' in part:
                time.sleep(3)
            time.sleep(0.1)
        self.wfile.write(b'data: [DONE]\n\n')
server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), API)
pi = d / 'pi'
pi.mkdir()
provider = 'shiye-local-test'
(pi / 'models.json').write_text(json.dumps({'providers': {provider: {'baseUrl': f'http://127.0.0.1:{server.server_port}/v1', 'api': 'openai-completions', 'apiKey': 'loopback', 'models': [{'id': 'model-a'}, {'id': 'model-b'}]}}}))
(pi / 'settings.json').write_text(json.dumps({'defaultProvider': provider, 'defaultModel': 'model-a'}))
threading.Thread(target=drag, daemon=True).start()
server.serve_forever()
