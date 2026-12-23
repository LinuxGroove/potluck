package com.linuxgroove.potluck;

import android.content.Context;
import android.view.Gravity;
import android.view.View;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;

import java.io.File;

/** What's on the screen until the game draws its first picture. */
final class Loading {
    private Loading() {}

    /** The game makes this file once it's drawing (potluck-android's lib.rs). */
    static File drawn(Context c) {
        return new File(c.getExternalFilesDir(null), "drawn");
    }

    static View view(Context c) {
        float d = c.getResources().getDisplayMetrics().density;
        LinearLayout page = new LinearLayout(c);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setGravity(Gravity.CENTER);
        page.setBackgroundColor(0xff101418);
        ImageView icon = new ImageView(c);
        icon.setImageResource(R.mipmap.potluck);
        page.addView(icon, new LinearLayout.LayoutParams((int) (112 * d), (int) (112 * d)));
        TextView says = new TextView(c);
        says.setText("Getting the world ready. The first time takes longest.");
        says.setTextColor(0xffffffff);
        says.setTextSize(16);
        says.setGravity(Gravity.CENTER);
        says.setPadding(0, (int) (16 * d), 0, (int) (16 * d));
        page.addView(says);
        page.addView(new ProgressBar(c));
        return page;
    }
}
