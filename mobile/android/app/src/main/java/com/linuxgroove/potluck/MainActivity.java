package com.linuxgroove.potluck;

import android.content.Context;
import android.net.wifi.WifiManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;

import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;

import com.google.androidgamesdk.GameActivity;

/**
 * The window the game draws in; the game itself is crates/potluck-android.
 * It has a process of its own, since starting the game holds this thread up.
 */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("potluck_android");
    }

    private WifiManager.MulticastLock lan;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        hideBars();
        // the game's own surface is black until it has made its world
        View loading = Loading.view(this);
        addContentView(loading, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        Handler later = new Handler(Looper.getMainLooper());
        later.post(new Runnable() {
            @Override
            public void run() {
                if (Loading.drawn(MainActivity.this).exists()) {
                    ((ViewGroup) loading.getParent()).removeView(loading);
                } else {
                    later.postDelayed(this, 100);
                }
            }
        });
        // without this Wi-Fi drops what worlds nearby say about themselves
        WifiManager wifi = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
        if (wifi != null) {
            lan = wifi.createMulticastLock("potluck");
            lan.setReferenceCounted(false);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (lan != null) {
            lan.acquire();
        }
    }

    @Override
    protected void onPause() {
        if (lan != null) {
            lan.release();
        }
        super.onPause();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) {
            hideBars();
        }
    }

    @Override
    protected void onDestroy() {
        // the game can start only once in a process, and it saved as it went
        // to the background, so the next start gets a new process
        android.os.Process.killProcess(android.os.Process.myPid());
        super.onDestroy();
    }

    /** The whole screen is the game's; a swipe from an edge shows the bars a moment. */
    private void hideBars() {
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        WindowInsetsControllerCompat bars = WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView());
        bars.setSystemBarsBehavior(WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        bars.hide(WindowInsetsCompat.Type.systemBars());
    }
}
