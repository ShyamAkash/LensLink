package dev.lenslink;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.net.*;
import android.os.*;
import android.view.*;
import android.webkit.*;
import android.widget.*;
import java.net.*;
import java.io.*;

public final class MainActivity extends Activity {
    private Button toggle;
    private TextView label;
    private WebView browser;
    private Lantern server;
    private CameraFeed camera;
    private ConnectivityManager network;
    private final Handler ui = new Handler(Looper.getMainLooper());

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        network = getSystemService(ConnectivityManager.class);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(0xff101316);
        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        int pad = Math.round(12 * getResources().getDisplayMetrics().density);
        bar.setPadding(pad, pad, pad, pad);
        label = new TextView(this);
        label.setTextColor(Color.WHITE);
        label.setTextSize(15);
        label.setTextIsSelectable(true);
        toggle = new Button(this);
        toggle.setText("Start camera");
        toggle.setOnClickListener(v -> {
            if (server != null) stop("Camera off");
            else if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED)
                requestPermissions(new String[]{Manifest.permission.CAMERA}, 1);
            else start();
        });
        bar.addView(label, new LinearLayout.LayoutParams(0, -2, 1));
        bar.addView(toggle);
        root.addView(bar);
        browser = new WebView(this);
        browser.setBackgroundColor(0xff101316);
        browser.getSettings().setJavaScriptEnabled(true);
        browser.getSettings().setAllowFileAccess(false);
        browser.getSettings().setAllowContentAccess(false);
        browser.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest r) {
                return true;
            }
        });
        root.addView(browser, new LinearLayout.LayoutParams(-1, 0, 1));
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (Build.VERSION.SDK_INT >= 35) {
                android.graphics.Insets bars = insets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout());
                v.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            }
            return insets;
        });
        setContentView(root);
        notice("LensLink");
    }

    private void notice(String message) {
        label.setText(message + "\nAnyone on this Wi-Fi can view and control the camera while sharing.");
    }

    @Override public void onRequestPermissionsResult(int code, String[] perms, int[] grants) {
        super.onRequestPermissionsResult(code, perms, grants);
        if (code == 1 && grants.length > 0 && grants[0] == PackageManager.PERMISSION_GRANTED) start();
        else notice("Allow camera access to start");
    }

    private Inet4Address wifi() {
        for (Network n : network.getAllNetworks()) {
            NetworkCapabilities cap = network.getNetworkCapabilities(n);
            LinkProperties link = network.getLinkProperties(n);
            if (cap == null || link == null || !cap.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                    || !cap.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)) continue;
            for (LinkAddress addr : link.getLinkAddresses()) {
                if (addr.getAddress() instanceof Inet4Address) return (Inet4Address) addr.getAddress();
            }
        }
        return null;
    }

    private final Runnable checkWifi = new Runnable() {
        public void run() {
            if (server == null) return;
            if (!server.address.equals(wifi())) stop("Wi-Fi changed. Start again.");
            else ui.postDelayed(this, 1500);
        }
    };

    private void start() {
        if (server != null) return;
        try {
            Inet4Address ip = wifi();
            if (ip == null) { notice("Connect to Wi-Fi first"); return; }
            byte[] page;
            try (InputStream in = getAssets().open("index.html");
                 ByteArrayOutputStream bytes = new ByteArrayOutputStream()) {
                byte[] block = new byte[4096];
                int n;
                while ((n = in.read(block)) > 0) bytes.write(block, 0, n);
                page = bytes.toByteArray();
            }
            camera = new CameraFeed(this);
            server = new Lantern(ip, page, camera);
            server.start();
            camera.start();
            String url = "http://" + ip.getHostAddress() + ":8080/";
            label.setText("Open on this Wi-Fi\n" + url);
            toggle.setText("Stop");
            browser.loadUrl(url);
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            ui.post(checkWifi);
        } catch (Exception e) { stop("Cannot start. " + e.getMessage()); }
    }

    private void stop(String message) {
        ui.removeCallbacks(checkWifi);
        if (server != null) server.close();
        if (camera != null) camera.close();
        server = null;
        camera = null;
        browser.loadUrl("about:blank");
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        toggle.setText("Start camera");
        notice(message);
    }

    @Override public void onStop() {
        stop("Camera off");
        super.onStop();
    }

    @Override public void onDestroy() {
        browser.destroy();
        super.onDestroy();
    }
}
