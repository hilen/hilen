package org.hilen.mobile;

import android.app.Activity;
import android.content.Context;
import android.net.http.X509TrustManagerExtensions;
import android.graphics.Typeface;
import android.graphics.Color;
import android.content.res.Configuration;
import android.os.Bundle;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;
import javax.net.ssl.TrustManager;
import javax.net.ssl.TrustManagerFactory;
import javax.net.ssl.X509TrustManager;

public final class Main extends Activity {
    static { System.loadLibrary("hilen"); }
    private static native int execute(String folder, int workers, boolean diagnostics);
    private static FutureTask<String> program;

    private static Context context;
    static java.lang.ref.WeakReference<Main> foreground = new java.lang.ref.WeakReference<>(null);
    static final CountDownLatch firstFocus = new CountDownLatch(1);

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) firstFocus.countDown();
    }

    private static byte[] clipboard(int kind, byte[] input) throws IOException, InterruptedException {
        if (!firstFocus.await(3, TimeUnit.SECONDS)) return null;
        return ClipboardProvider.exchange(context, kind, input);
    }

    private static boolean verifyServer(String host, byte[][] encoded) throws GeneralSecurityException {
        CertificateFactory factory = CertificateFactory.getInstance("X.509");
        X509Certificate[] chain = new X509Certificate[encoded.length];
        for (int i = 0; i < chain.length; i++) {
            chain[i] = (X509Certificate)factory.generateCertificate(new ByteArrayInputStream(encoded[i]));
        }
        TrustManagerFactory managers = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
        managers.init((KeyStore)null);
        for (TrustManager manager : managers.getTrustManagers()) {
            if (manager instanceof X509TrustManager) {
                X509TrustManagerExtensions trust = new X509TrustManagerExtensions((X509TrustManager)manager);
                return !trust.checkServerTrusted(chain, chain[0].getPublicKey().getAlgorithm(), host).isEmpty();
            }
        }
        return false;
    }

    private String runProgram() {
        File root = getFilesDir();
        int workers = getIntent().getIntExtra("workers", 0);
        int status = execute(root.getAbsolutePath(), workers >= 1 && workers <= 64 ? workers : 0,
                             getIntent().getBooleanExtra("diagnostics", false));
        StringBuilder text = new StringBuilder();
        for (String file : new String[]{"output.txt", "errors.txt"}) {
            try {
                text.append(new String(Files.readAllBytes(new File(root, file).toPath()), StandardCharsets.UTF_8));
            } catch (IOException error) {
                text.append(error.getMessage()).append("\n");
            }
        }
        return text.append("\nExit code ").append(status).toString();
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        foreground = new java.lang.ref.WeakReference<>(this);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        TextView output = new TextView(this);
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                       == Configuration.UI_MODE_NIGHT_YES;
        int lightBars = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                      | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        output.setTextColor(dark ? Color.WHITE : Color.BLACK);
        output.setTypeface(Typeface.MONOSPACE);
        output.setTextSize(15);
        output.setTextIsSelectable(true);
        int pad = Math.round(16 * getResources().getDisplayMetrics().density);
        output.setPadding(pad, pad, pad, pad);
        output.setText("Running...");
        ScrollView scroll = new ScrollView(this);
        scroll.addView(output);
        TextView title = new TextView(this);
        title.setText(getTitle());
        title.setTextSize(20);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextColor(output.getCurrentTextColor());
        title.setPadding(pad, pad, pad, 0);
        title.setAccessibilityHeading(true);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.addView(title);
        page.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
        page.setOnApplyWindowInsetsListener((view, insets) -> {
            android.graphics.Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return insets;
        });
        setContentView(page);
        scroll.post(() -> {
            WindowInsetsController bars = scroll.getWindowInsetsController();
            if (bars != null) bars.setSystemBarsAppearance(dark ? 0 : lightBars, lightBars);
        });
        if (program == null) {
            context = getApplicationContext();
            program = new FutureTask<>(this::runProgram);
            new Thread(null, program, "Hilen", 8 * 1024 * 1024).start();
        }
        new Thread(() -> {
            try {
                String text = program.get();
                runOnUiThread(() -> {
                    output.setText(text);
                    scroll.post(() -> scroll.scrollTo(0, 0));
                });
            } catch (Exception error) {
                runOnUiThread(() -> output.setText(error.toString()));
            }
        }).start();
    }
}
