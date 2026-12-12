package dev.lenslink;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;

final class Lantern implements Closeable {
    interface Feed {
        String command(String path, String body) throws Exception;
        byte[] next(byte[] previous) throws InterruptedException;
    }
    final Inet4Address address;
    private final byte[] page;
    private final Feed feed;
    private final ServerSocket listener;
    private final Set<Socket> clients = ConcurrentHashMap.newKeySet();
    private final Semaphore streams = new Semaphore(10);
    private final ThreadPoolExecutor pool = new ThreadPoolExecutor(0, 20, 10, TimeUnit.SECONDS,
            new SynchronousQueue<>());

    Lantern(Inet4Address ip, byte[] page, Feed feed) throws IOException {
        address = ip;
        this.page = page;
        this.feed = feed;
        listener = new ServerSocket();
        listener.setReuseAddress(true);
        listener.bind(new InetSocketAddress(ip, 8080));
    }

    void start() {
        new Thread(() -> {
            while (!listener.isClosed()) {
                try {
                    Socket socket = listener.accept();
                    clients.add(socket);
                    try { pool.execute(() -> handle(socket)); }
                    catch (RejectedExecutionException busy) {
                        clients.remove(socket);
                        socket.close();
                    }
                } catch (IOException e) {
                    if (!listener.isClosed()) close();
                }
            }
        }, "WiFi listener").start();
    }

    private static String line(InputStream in) throws IOException {
        StringBuilder s = new StringBuilder();
        while (s.length() < 4096) {
            int b = in.read();
            if (b < 0) throw new EOFException();
            if (b == '\n') return s.toString();
            if (b != '\r') s.append((char)b);
        }
        throw new IOException("Header too long");
    }

    private static void write(OutputStream out, String text) throws IOException {
        out.write(text.getBytes(StandardCharsets.US_ASCII));
    }

    private static void headers(OutputStream out, String status, String type) throws IOException {
        write(out, "HTTP/1.1 " + status + "\r\nContent-Type: " + type +
            "\r\nConnection: close\r\nCache-Control: no-store\r\nX-Frame-Options: DENY" +
            "\r\nCross-Origin-Resource-Policy: same-origin\r\nX-Content-Type-Options: nosniff" +
            "\r\nContent-Security-Policy: default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\n");
    }

    private static void send(OutputStream out, String status, String type, byte[] body) throws IOException {
        headers(out, status, type);
        write(out, "Content-Length: " + body.length + "\r\n\r\n");
        out.write(body);
        out.flush();
    }

    private static void message(OutputStream out, String status, String text) throws IOException {
        send(out, status, "text/plain; charset=utf-8", text.getBytes(StandardCharsets.UTF_8));
    }

    private void handle(Socket socket) {
        try (Socket connection = socket) {
            socket.setSoTimeout(4000);
            socket.setTcpNoDelay(true);
            InputStream in = new BufferedInputStream(socket.getInputStream());
            OutputStream out = new BufferedOutputStream(socket.getOutputStream());
            String[] request = line(in).split(" ");
            if (request.length != 3) return;
            Map<String, String> h = new HashMap<>();
            for (int i = 0; i < 64; i++) {
                String header = line(in);
                if (header.isEmpty()) break;
                int sep = header.indexOf(':');
                if (sep <= 0 || i == 63) return;
                h.put(header.substring(0, sep).toLowerCase(Locale.ROOT), header.substring(sep+1).trim());
            }
            String host = address.getHostAddress() + ":8080";
            if (!host.equals(h.get("host")) || !("http://" + host).equals(h.getOrDefault("origin", "http://" + host))
                    || "cross-site".equals(h.get("sec-fetch-site"))) {
                message(out, "403 Forbidden", "Open the address shown on the phone");
                return;
            }
            String route = request[0] + " " + request[1].split("\\?", 2)[0];
            switch (route) {
                case "GET /":
                    send(out, "200 OK", "text/html; charset=utf-8", page);
                    return;
                case "GET /v1/preview.mjpg":
                    if (!streams.tryAcquire()) { message(out, "503 Busy", "Preview limit reached"); return; }
                    try { stream(out); } finally { streams.release(); }
                    return;
                case "GET /v1/frame.jpg":
                    byte[] jpeg = feed.next(null);
                    if (jpeg == null) message(out, "503 Busy", "Waiting for camera");
                    else send(out, "200 OK", "image/jpeg", jpeg);
                    return;
                case "GET /v1/cameras":
                case "GET /v1/state":
                case "PATCH /v1/state":
                case "POST /v1/focus":
                    break;
                default:
                    message(out, "404 Not Found", "Unknown route");
                    return;
            }
            String body = "";
            if (!request[0].equals("GET")) {
                int length = Integer.parseInt(h.getOrDefault("content-length", "0"));
                if (length < 2 || length > 2048 || !h.getOrDefault("content-type", "")
                        .split(";",2)[0].trim().equalsIgnoreCase("application/json")) {
                    message(out, "400 Bad Request", "Send a JSON object up to 2048 bytes");
                    return;
                }
                byte[] data = new byte[length];
                new DataInputStream(in).readFully(data);
                body = new String(data, StandardCharsets.UTF_8);
            }
            String result;
            try { result = feed.command(route, body); }
            catch (Exception e) {
                message(out, "400 Bad Request", Objects.toString(e.getMessage(), "Invalid controls"));
                return;
            }
            send(out, "200 OK", "application/json", result.getBytes(StandardCharsets.UTF_8));
        } catch (IOException | InterruptedException | NumberFormatException ignored) {
            // A viewer may close the connection between any two frames.
        } finally { clients.remove(socket); }
    }

    private void stream(OutputStream out) throws IOException, InterruptedException {
        headers(out, "200 OK", "multipart/x-mixed-replace; boundary=lensframe");
        write(out, "\r\n");
        out.flush();
        byte[] last = null;
        while (!listener.isClosed()) {
            byte[] jpeg = feed.next(last);
            if (jpeg == null) return;
            write(out, "--lensframe\r\nContent-Type: image/jpeg\r\nContent-Length: " + jpeg.length + "\r\n\r\n");
            out.write(jpeg);
            write(out, "\r\n");
            out.flush();
            last = jpeg;
        }
    }

    @Override public void close() {
        try { listener.close(); } catch (IOException ignored) {}
        for (Socket s : clients) try { s.close(); } catch (IOException ignored) {}
        pool.shutdownNow();
    }
}
