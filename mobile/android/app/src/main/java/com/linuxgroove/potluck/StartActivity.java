package com.linuxgroove.potluck;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.ApplicationExitInfo;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.List;

/**
 * What opens from the icon: a loading screen while the game starts in a
 * process of its own, and, when the game stopped by itself, what it said, to
 * share. A phone has nowhere else to look for that.
 */
public class StartActivity extends Activity {
    private static final int MOST = 60000;

    private SharedPreferences prefs;
    private boolean playing;
    /** Something else, most likely the game, has been in front of this. */
    private boolean gone;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("start", MODE_PRIVATE);
        getWindow().setFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN, WindowManager.LayoutParams.FLAG_FULLSCREEN);
        setContentView(Loading.view(this));
        playing = state != null && state.getBoolean("playing");
        if (!playing) {
            String why = wentWrong();
            if (why != null) {
                report(why);
            } else {
                play();
            }
        }
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putBoolean("playing", playing);
    }

    /** Back here after the game: it was left, or it stopped by itself. */
    @Override
    protected void onResume() {
        super.onResume();
        if (!playing || !gone) {
            return;
        }
        gone = false;
        setContentView(Loading.view(this));
        // Android takes a moment to write down why
        new Handler(Looper.getMainLooper()).postDelayed(() -> {
            playing = false;
            String why = wentWrong();
            if (why != null) {
                report(why);
            } else {
                finish();
            }
        }, 1200);
    }

    @Override
    protected void onPause() {
        super.onPause();
        gone = true;
    }

    private void play() {
        playing = true;
        Loading.drawn(this).delete();
        prefs.edit().putLong("started", System.currentTimeMillis()).apply();
        startActivity(new Intent(this, MainActivity.class));
        overridePendingTransition(0, 0);
    }

    /** Why the last game stopped, unless a player left it; null if all's well. */
    private String wentWrong() {
        long started = prefs.getLong("started", 0);
        if (started == 0) {
            return null;
        }
        prefs.edit().remove("started").apply();
        String why = Loading.drawn(this).exists() ? null : "It stopped before it drew anything.";
        if (Build.VERSION.SDK_INT >= 30) {
            ActivityManager am = (ActivityManager) getSystemService(Context.ACTIVITY_SERVICE);
            List<ApplicationExitInfo> exits = am.getHistoricalProcessExitReasons(getPackageName(), 0, 10);
            for (ApplicationExitInfo e : exits) {
                if (e.getTimestamp() < started || !e.getProcessName().endsWith(":game")) {
                    continue;
                }
                boolean left = e.getReason() == ApplicationExitInfo.REASON_USER_REQUESTED
                        || e.getReason() == ApplicationExitInfo.REASON_EXIT_SELF && e.getStatus() == 0
                        || e.getReason() == ApplicationExitInfo.REASON_SIGNALED && e.getStatus() == 9;
                if (left && why == null) {
                    return null;
                }
                StringBuilder s = new StringBuilder(why == null ? "" : why + "\n");
                s.append(e).append('\n');
                try (InputStream trace = e.getTraceInputStream()) {
                    if (trace != null) {
                        s.append(words(read(trace, 4 * MOST)));
                    }
                } catch (IOException ignored) {
                    // the reason is still worth having
                }
                return s.toString();
            }
        }
        return why;
    }

    private void report(String why) {
        // so the game can let go of a lighting setting that stopped it (render.rs's recover)
        try {
            new File(getExternalFilesDir(null), "stopped").createNewFile();
        } catch (IOException ignored) {
            // it starts as it did
        }
        StringBuilder s = new StringBuilder();
        s.append(Build.MANUFACTURER).append(' ').append(Build.MODEL).append(", Android ").append(Build.VERSION.RELEASE).append('\n');
        s.append(cut(why, MOST / 2)).append("\n\n");
        File logs = new File(getExternalFilesDir(null), "logs");
        File newest = null;
        File[] all = logs.listFiles((dir, name) -> name.startsWith("crash-"));
        for (File f : all == null ? new File[0] : all) {
            if (newest == null || f.lastModified() > newest.lastModified()) {
                newest = f;
            }
        }
        for (File f : new File[] {newest, new File(logs, "potluck.log")}) {
            if (f != null && f.exists()) {
                try (InputStream in = new FileInputStream(f)) {
                    String text = new String(read(in, 4000000), StandardCharsets.UTF_8);
                    // how it began says which graphics card; how it ended says why
                    String shown = text.length() > MOST / 2 ? text.substring(0, MOST / 8) + "\n...\n" + text.substring(text.length() - MOST / 4) : text;
                    s.append("== ").append(f.getName()).append('\n').append(shown).append('\n');
                } catch (IOException e) {
                    s.append(f.getName()).append(": ").append(e).append('\n');
                }
            }
        }
        String everything = s.toString();

        int pad = (int) (16 * getResources().getDisplayMetrics().density);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(pad * 2, pad, pad * 2, pad);
        page.setBackgroundColor(0xff101418);
        TextView head = new TextView(this);
        head.setText("Potluck stopped by itself last time. Share this and it can be fixed. It has your phone's model and the game's log.");
        head.setTextColor(0xffffffff);
        head.setTextSize(17);
        page.addView(head);
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.START);
        row.addView(button("Share", () -> {
            Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, "Potluck stopped").putExtra(Intent.EXTRA_TEXT, everything);
            startActivity(Intent.createChooser(send, "Share the log"));
        }));
        row.addView(button("Copy", () -> ((ClipboardManager) getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Potluck", everything))));
        row.addView(button("Play again", () -> {
            setContentView(Loading.view(this));
            play();
        }));
        page.addView(row);
        TextView text = new TextView(this);
        text.setText(cut(everything, 20000));
        text.setTextColor(0xffb8c4cc);
        text.setTextSize(11);
        text.setTextIsSelectable(true);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(text);
        page.addView(scroll);
        setContentView(page);
    }

    private Button button(String name, Runnable does) {
        Button b = new Button(this);
        b.setText(name);
        b.setAllCaps(false);
        b.setOnClickListener(v -> does.run());
        return b;
    }

    private static String cut(String s, int most) {
        return s.length() > most ? s.substring(0, most) + "\n..." : s;
    }

    private static byte[] read(InputStream in, int most) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] b = new byte[16384];
        for (int n; out.size() < most && (n = in.read(b)) > 0; ) {
            out.write(b, 0, n);
        }
        return out.toByteArray();
    }

    /** The readable runs in a trace, which for a native crash isn't text. */
    private static String words(byte[] b) {
        StringBuilder s = new StringBuilder();
        int from = 0;
        for (int i = 0; i <= b.length; i++) {
            if (i < b.length && (b[i] >= 32 && b[i] < 127 || b[i] == '\t')) {
                continue;
            }
            if (i - from >= 4) {
                s.append(new String(b, from, i - from, StandardCharsets.US_ASCII)).append('\n');
            }
            from = i + 1;
        }
        return s.toString();
    }
}
