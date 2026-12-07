#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""M1-W34（R-20261204-102）行为实测辅助：本地最小代理进程（SOCKS5 + HTTP CONNECT）。

- SOCKS5：RFC 1928 方法协商（仅 NO_AUTH）+ CONNECT，转发任意目标；
- HTTP CONNECT：RFC 7231 隧道（无认证）；
- 每条连接打印一行日志（协议/目标/字节数），作为实测证据输出。

用法：python proxy_mock_server.py [socks_port] [http_port]
默认 127.0.0.1:18080（SOCKS5）/ 127.0.0.1:18081（HTTP CONNECT）。Ctrl-C 退出。
"""
import socket
import socketserver
import struct
import sys
import threading

SOCKS_PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 18080
HTTP_PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 18081
log_lock = threading.Lock()


def log(line: str) -> None:
    with log_lock:
        print(line, flush=True)


def pipe(a: socket.socket, b: socket.socket) -> None:
    try:
        while True:
            data = a.recv(65536)
            if not data:
                break
            b.sendall(data)
    except OSError:
        pass
    finally:
        try:
            b.shutdown(socket.SHUT_WR)
        except OSError:
            pass


class Socks5Handler(socketserver.BaseRequestHandler):
    def handle(self) -> None:  # noqa: C901
        s = self.request
        try:
            head = s.recv(2)
            if len(head) < 2 or head[0] != 0x05:
                return
            nmethods = head[1]
            methods = s.recv(nmethods)
            if 0x00 not in methods:
                s.sendall(b"\x05\xff")
                return
            s.sendall(b"\x05\x00")
            req = s.recv(4)
            if len(req) < 4 or req[1] != 0x01:
                s.sendall(b"\x05\x07\x00\x01\x00\x00\x00\x00\x00\x00")
                return
            atyp = req[3]
            if atyp == 0x01:
                addr = socket.inet_ntoa(s.recv(4))
            elif atyp == 0x03:
                ln = s.recv(1)[0]
                addr = s.recv(ln).decode("idna")
            elif atyp == 0x04:
                addr = socket.inet_ntop(socket.AF_INET6, s.recv(16))
            else:
                return
            port = struct.unpack("!H", s.recv(2))[0]
            target = None
            err_rep = b"\x05\x05\x00\x01\x00\x00\x00\x00\x00\x00"  # 0x05 conn refused
            try:
                target = socket.create_connection((addr, port), timeout=10)
                s.sendall(b"\x05\x00\x00\x01" + socket.inet_aton("127.0.0.1") + b"\x00\x00")
            except OSError as e:
                log(f"SOCKS5 FAIL -> {addr}:{port}: {e}")
                s.sendall(err_rep)
                return
            log(f"SOCKS5 CONNECT {addr}:{port} ESTABLISHED")
            t1 = threading.Thread(target=pipe, args=(s, target), daemon=True)
            t2 = threading.Thread(target=pipe, args=(target, s), daemon=True)
            t1.start()
            t2.start()
            t1.join()
            t2.join()
            log(f"SOCKS5 CLOSE {addr}:{port}")
        except OSError as e:
            log(f"SOCKS5 handler error: {e}")


class Socks5Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


class HttpConnectHandler(socketserver.BaseRequestHandler):
    def handle(self) -> None:
        s = self.request
        try:
            req = b""
            while not req.endswith(b"\r\n\r\n"):
                chunk = s.recv(4096)
                if not chunk:
                    return
                req += chunk
                if len(req) > 16384:
                    return
            first = req.split(b"\r\n", 1)[0].decode("latin-1")
            parts = first.split(" ")
            if len(parts) < 2 or parts[0] != "CONNECT":
                s.sendall(b"HTTP/1.1 405 Method Not Allowed\r\n\r\n")
                return
            hostport = parts[1]
            addr, _, port_s = hostport.rpartition(":")
            try:
                target = socket.create_connection((addr, int(port_s)), timeout=10)
                s.sendall(b"HTTP/1.1 200 Connection established\r\n\r\n")
            except OSError as e:
                log(f"HTTP FAIL -> {hostport}: {e}")
                s.sendall(b"HTTP/1.1 502 Bad Gateway\r\n\r\n")
                return
            log(f"HTTP CONNECT {hostport} ESTABLISHED")
            t1 = threading.Thread(target=pipe, args=(s, target), daemon=True)
            t2 = threading.Thread(target=pipe, args=(target, s), daemon=True)
            t1.start()
            t2.start()
            t1.join()
            t2.join()
            log(f"HTTP CLOSE {hostport}")
        except OSError as e:
            log(f"HTTP handler error: {e}")


class HttpServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


if __name__ == "__main__":
    t = threading.Thread(
        target=Socks5Server(("127.0.0.1", SOCKS_PORT), Socks5Handler).serve_forever,
        daemon=True,
    )
    t.start()
    log(f"SOCKS5 listening on 127.0.0.1:{SOCKS_PORT}")
    t2 = threading.Thread(
        target=HttpServer(("127.0.0.1", HTTP_PORT), HttpConnectHandler).serve_forever,
        daemon=True,
    )
    t2.start()
    log(f"HTTP CONNECT listening on 127.0.0.1:{HTTP_PORT}")
    try:
        while True:
            threading.Event().wait(3600)
    except KeyboardInterrupt:
        log("bye")
