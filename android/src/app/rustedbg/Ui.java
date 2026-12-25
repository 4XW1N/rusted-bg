package app.rustedbg;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.app.WallpaperInfo;
import android.app.WallpaperManager;
import android.content.ActivityNotFoundException;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.animation.DecelerateInterpolator;
import android.widget.ImageView;
import android.widget.TextView;
import android.widget.Toast;

/** Colours and small building blocks, following DESIGN.md. */
final class Ui {
    static final int BACKGROUND = 0xFF101115, SURFACE = 0xFF202127, BORDER = 0xFF34343D, ACCENT = 0xFFFA7842,
        TEXT = 0xFFF4F3F1, MUTED = 0xFFA0A0AC;

    private Ui() {}

    static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    static TextView text(Context c, String value, float size, int color, boolean strong) {
        TextView t = new TextView(c);
        t.setText(value);
        t.setTextSize(size);
        t.setTextColor(color);
        if (strong) t.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        return t;
    }

    static Drawable box(Context c, int fill, int border, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        d.setCornerRadius(dp(c, radius));
        if (border != 0) d.setStroke(dp(c, border == ACCENT ? 2 : 1), border);
        return d;
    }

    static Drawable touchable(Context c, Drawable base) {
        return new RippleDrawable(ColorStateList.valueOf(0x33FFFFFF), base, null);
    }

    static TextView button(Context c, String label, boolean primary, View.OnClickListener action) {
        TextView b = text(c, label, 15, primary ? BACKGROUND : TEXT, true);
        b.setGravity(Gravity.CENTER);
        b.setMinHeight(dp(c, 48));
        b.setPadding(dp(c, 16), 0, dp(c, 16), 0);
        b.setBackground(touchable(c, box(c, primary ? ACCENT : SURFACE, primary ? 0 : BORDER, 8)));
        b.setOnClickListener(action);
        return b;
    }

    static ImageView iconButton(Context c, int icon, String label, View.OnClickListener action) {
        ImageView b = new ImageView(c);
        b.setImageResource(icon);
        b.setScaleType(ImageView.ScaleType.CENTER);
        b.setContentDescription(label);
        b.setBackground(touchable(c, box(c, 0xB3101115, BORDER, 8)));
        b.setOnClickListener(action);
        return b;
    }

    /** Draws behind the system bars. */
    static void fillScreen(Activity a) {
        a.getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }

    /** False when the user has turned animations off in the phone's settings. */
    static boolean animates() {
        return ValueAnimator.areAnimatorsEnabled();
    }

    /** Lets a view fade in while it settles into its place. */
    static void enter(View v, long delay) {
        if (!animates()) return;
        v.setAlpha(0f);
        v.setTranslationY(dp(v.getContext(), 36));
        v.animate().alpha(1f).translationY(0f).setStartDelay(delay).setDuration(420)
            .setInterpolator(new DecelerateInterpolator(2f));
    }

    /** The view gives way a little under the finger. */
    static void pressable(View v) {
        v.setOnTouchListener((view, event) -> {
            int action = event.getActionMasked();
            if (action == MotionEvent.ACTION_DOWN) view.animate().scaleX(0.97f).scaleY(0.97f).setStartDelay(0).setDuration(120);
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                view.animate().scaleX(1f).scaleY(1f).setStartDelay(0).setDuration(180);
            }
            return false;
        });
    }

    static boolean active(Context c) {
        WallpaperInfo info = WallpaperManager.getInstance(c).getWallpaperInfo();
        return info != null && c.getPackageName().equals(info.getPackageName());
    }

    /** Call after saving the choice. True when the running wallpaper follows it; otherwise Android asks. */
    static boolean useWallpaper(Activity a) {
        if (active(a)) return true;
        try {
            a.startActivity(new Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER)
                .putExtra(WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT, new ComponentName(a, LiveWallpaper.class)));
        } catch (ActivityNotFoundException e) {
            try {
                a.startActivity(new Intent(WallpaperManager.ACTION_LIVE_WALLPAPER_CHOOSER));
            } catch (ActivityNotFoundException none) {
                Toast.makeText(a, "This phone does not support live wallpapers", Toast.LENGTH_LONG).show();
            }
        }
        return false;
    }
}
