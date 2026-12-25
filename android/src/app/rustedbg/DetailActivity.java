package app.rustedbg;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.SeekBar;
import android.widget.TextView;
import java.util.function.Consumer;

/** One scene, running full screen behind its colours and sliders. Tap the picture to hide them. */
public final class DetailActivity extends Activity {
    private SceneView scene;
    private Look look;
    private LinearLayout panel, palettes, sliders;
    private LogoView pulse;
    private TextView set;
    private View back;
    private boolean open = true;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        look = Look.load(this, Scene.find(this, getIntent().getStringExtra("scene")));
        if (state != null) {
            look.palette = state.getInt("palette");
            look.speed = state.getFloat("speed");
            look.brightness = state.getFloat("brightness");
            look.density = state.getFloat("density");
        }
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Ui.BACKGROUND);
        scene = new SceneView(this, look, true);
        scene.setContentDescription("Show or hide the controls");
        scene.setOnClickListener(v -> slide(!open));
        root.addView(scene, new FrameLayout.LayoutParams(-1, -1));
        pulse = new LogoView(this);
        pulse.setVisibility(View.GONE);
        root.addView(pulse, new FrameLayout.LayoutParams(-1, -1));

        panel = panel();
        root.addView(panel, new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM));
        int size = Ui.dp(this, 48), side = Ui.dp(this, 16);
        back = Ui.iconButton(this, R.drawable.back, "Back", v -> finishAfterTransition());
        FrameLayout.LayoutParams corner = new FrameLayout.LayoutParams(size, size);
        corner.leftMargin = side;
        root.addView(back, corner);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            corner.topMargin = insets.getSystemWindowInsetTop() + side / 2;
            back.setLayoutParams(corner);
            panel.setPadding(side, side / 2, side, side + insets.getSystemWindowInsetBottom());
            return insets;
        });
        Ui.fillScreen(this);
        setContentView(root);
        if (state == null && Ui.animates()) {
            panel.setVisibility(View.INVISIBLE);
            panel.post(() -> {
                panel.setTranslationY(panel.getHeight());
                panel.setVisibility(View.VISIBLE);
                panel.animate().translationY(0f).setStartDelay(180).setDuration(420).setInterpolator(new DecelerateInterpolator(2f));
            });
        }
    }

    private void slide(boolean up) {
        open = up;
        panel.animate().translationY(up ? 0f : panel.getHeight()).setStartDelay(0).setDuration(260).setInterpolator(new DecelerateInterpolator(2f));
        back.animate().alpha(up ? 1f : 0f).setDuration(180);
        back.setClickable(up);
    }

    private LinearLayout panel() {
        LinearLayout p = new LinearLayout(this);
        p.setOrientation(LinearLayout.VERTICAL);
        p.setClickable(true);
        GradientDrawable sheet = new GradientDrawable();
        sheet.setColor(0xF2101115);
        float r = Ui.dp(this, 20);
        sheet.setCornerRadii(new float[] {r, r, r, r, 0, 0, 0, 0});
        p.setBackground(sheet);

        LinearLayout head = new LinearLayout(this);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(Ui.text(this, look.scene.name, 22, Ui.TEXT, true), new LinearLayout.LayoutParams(0, -2, 1f));
        TextView reset = Ui.text(this, "Reset", 14, Ui.MUTED, true);
        reset.setGravity(Gravity.CENTER);
        reset.setMinHeight(Ui.dp(this, 48));
        reset.setPadding(Ui.dp(this, 12), 0, Ui.dp(this, 12), 0);
        reset.setBackground(Ui.touchable(this, Ui.box(this, 0, 0, 8)));
        reset.setOnClickListener(v -> {
            look.reset();
            fillPalettes();
            fillSliders();
            changed();
        });
        head.addView(reset);
        p.addView(head);
        TextView about = Ui.text(this, look.scene.description, 14, Ui.MUTED, false);
        about.setPadding(0, 0, 0, Ui.dp(this, 14));
        p.addView(about);

        palettes = new LinearLayout(this);
        HorizontalScrollView strip = new HorizontalScrollView(this);
        strip.setHorizontalScrollBarEnabled(false);
        strip.addView(palettes);
        p.addView(strip);
        fillPalettes();
        sliders = new LinearLayout(this);
        sliders.setOrientation(LinearLayout.VERTICAL);
        sliders.setPadding(0, Ui.dp(this, 8), 0, Ui.dp(this, 12));
        p.addView(sliders);
        fillSliders();

        set = Ui.button(this, "Set wallpaper", true, v -> {
            look.apply(this);
            if (Ui.useWallpaper(this)) celebrate();
        });
        p.addView(set, new LinearLayout.LayoutParams(-1, -2));
        return p;
    }

    /** The hexagon of the setup opens over the picture, and the button says what happened. */
    private void celebrate() {
        set.setText("On your screen now");
        if (!Ui.animates()) return;
        pulse.size = Ui.dp(this, 96);
        pulse.centerX = pulse.getRootView().getWidth() / 2f;
        pulse.centerY = panel.getTop() / 2f;
        pulse.setVisibility(View.VISIBLE);
        ValueAnimator run = ValueAnimator.ofFloat(0f, 1.6f);
        run.setDuration(1600);
        run.setInterpolator(null);
        run.addUpdateListener(a -> {
            float t = (float) a.getAnimatedValue();
            pulse.built = Math.min(1f, t / 0.7f);
            pulse.pulse = (t - 0.55f) / 1.05f;
            pulse.setAlpha(Math.min(1f, (1.6f - t) / 0.35f));
            pulse.invalidate();
            if (t >= 1.6f) pulse.setVisibility(View.GONE);
        });
        run.start();
    }

    private void changed() {
        set.setText("Set wallpaper");
    }

    /** The four colours of a palette side by side. */
    private static final class Swatch extends View {
        private final Paint paint = new Paint();
        private final int[][] colors;

        Swatch(Context context, int[][] colors) {
            super(context);
            this.colors = colors;
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float w = getWidth() / 4f;
            for (int i = 0; i < 4; i++) {
                paint.setColor(0xFF000000 | colors[i][0] << 16 | colors[i][1] << 8 | colors[i][2]);
                canvas.drawRect(w * i, 0, w * (i + 1) + 1, getHeight(), paint);
            }
        }
    }

    private void fillPalettes() {
        palettes.removeAllViews();
        for (int i = 0; i < look.scene.palettes.size(); i++) {
            int index = i;
            boolean chosen = i == look.palette;
            String name = look.scene.paletteNames.get(i);
            LinearLayout tile = new LinearLayout(this);
            tile.setOrientation(LinearLayout.VERTICAL);
            tile.setBackground(Ui.box(this, Ui.SURFACE, 0, 8));
            tile.setClipToOutline(true);
            tile.setForeground(Ui.touchable(this, Ui.box(this, 0, chosen ? Ui.ACCENT : Ui.BORDER, 8)));
            tile.addView(new Swatch(this, look.scene.palettes.get(i)), new LinearLayout.LayoutParams(-1, Ui.dp(this, 34)));
            TextView label = Ui.text(this, name, 13, chosen ? Ui.TEXT : Ui.MUTED, true);
            label.setGravity(Gravity.CENTER);
            tile.addView(label, new LinearLayout.LayoutParams(-1, Ui.dp(this, 30)));
            tile.setContentDescription(name);
            tile.setSelected(chosen);
            tile.setOnClickListener(v -> {
                look.palette = index;
                fillPalettes();
                changed();
            });
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(Ui.dp(this, 84), -2);
            at.rightMargin = Ui.dp(this, 8);
            palettes.addView(tile, at);
        }
    }

    private void fillSliders() {
        sliders.removeAllViews();
        slider("Speed", 0f, 3f, look.speed, v -> look.speed = v);
        slider("Brightness", 0.3f, 1.6f, look.brightness, v -> look.brightness = v);
        if (look.scene.densityLabel != null) slider(look.scene.densityLabel, 0f, 1f, look.density, v -> look.density = v);
    }

    private void slider(String label, float min, float max, float value, Consumer<Float> change) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(Ui.dp(this, 44));
        row.addView(Ui.text(this, label, 14, Ui.TEXT, false), new LinearLayout.LayoutParams(Ui.dp(this, 112), -2));
        SeekBar bar = new SeekBar(this);
        bar.setMax(100);
        bar.setProgress(Math.round((value - min) / (max - min) * 100));
        bar.setContentDescription(label);
        bar.setProgressTintList(ColorStateList.valueOf(Ui.ACCENT));
        bar.setThumbTintList(ColorStateList.valueOf(Ui.ACCENT));
        bar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar b, int progress, boolean user) {
                if (!user) return;
                change.accept(min + (max - min) * progress / 100f);
                changed();
            }
            @Override public void onStartTrackingTouch(SeekBar b) {}
            @Override public void onStopTrackingTouch(SeekBar b) {}
        });
        row.addView(bar, new LinearLayout.LayoutParams(0, -2, 1f));
        sliders.addView(row);
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putInt("palette", look.palette);
        state.putFloat("speed", look.speed);
        state.putFloat("brightness", look.brightness);
        state.putFloat("density", look.density);
    }

    @Override protected void onStart() { super.onStart(); scene.run(true); }
    @Override protected void onStop() { scene.run(false); super.onStop(); }
    @Override protected void onDestroy() { scene.finish(); super.onDestroy(); }
}
