package app.rustedbg;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.ViewGroup;
import android.view.animation.LinearInterpolator;
import android.widget.FrameLayout;
import android.widget.TextView;

/**
 * The opening: the logo assembles while the sun rises behind it, as in the Windows setup. Then the
 * scene fades, and the logo grows and falls past the menu. A tap goes straight to that last part.
 */
final class Intro extends FrameLayout {
    /** Seconds. The menu starts to appear while the logo is on its way out. */
    private static final float LEAVE = 2.7f, MENU = 2.95f, END = 3.65f;
    private static final float SUN = 0.425f;

    private final Look look;
    private final FrameLayout backdrop;
    private final SceneView scene;
    private final LogoView logo;
    private final TextView name;
    private final Runnable showMenu, onOver;
    private final ValueAnimator clock = ValueAnimator.ofFloat(0f, END);
    private boolean started, shown, over;

    Intro(Context context, Runnable showMenu, Runnable onOver) {
        super(context);
        this.showMenu = showMenu;
        this.onOver = onOver;
        look = Look.of(Scene.find(context, "neon-horizon"));
        // The sunrise has the colours the user chose for this scene.
        look.palette = Look.load(context, look.scene).palette;
        look.sun = 0f;
        look.brightness = 0f;
        backdrop = new FrameLayout(context);
        backdrop.setBackgroundColor(Ui.BACKGROUND);
        scene = new SceneView(context, look, false);
        backdrop.addView(scene, new LayoutParams(-1, -1));
        FrameLayout shade = new FrameLayout(context);
        shade.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {0x00101115, 0xE6101115}));
        backdrop.addView(shade, new LayoutParams(-1, Ui.dp(context, 320), Gravity.BOTTOM));
        addView(backdrop, new LayoutParams(-1, -1));
        name = Ui.text(context, context.getString(R.string.app_name), 28, Ui.TEXT, true);
        name.setAlpha(0f);
        addView(name, new LayoutParams(-2, -2, Gravity.CENTER_HORIZONTAL));
        logo = new LogoView(context);
        logo.built = 0f;
        addView(logo, new LayoutParams(-1, -1));

        setClickable(true);
        setOnClickListener(v -> skip());
        clock.setDuration(Math.round(END * 1000));
        clock.setInterpolator(new LinearInterpolator());
        clock.addUpdateListener(a -> step((float) a.getAnimatedValue()));
        clock.addListener(new AnimatorListenerAdapter() {
            @Override public void onAnimationEnd(Animator a) { close(); }
        });
        scene.onReady(this::start);
        // A slow phone must not wait for the scene.
        postDelayed(this::start, 700);
        scene.run(true);
    }

    private void start() {
        if (started || over) return;
        started = true;
        clock.start();
    }

    private void skip() {
        start();
        if (clock.getCurrentPlayTime() < LEAVE * 1000) clock.setCurrentPlayTime(Math.round(LEAVE * 1000));
    }

    private static float smooth(float t) {
        t = Math.max(0f, Math.min(1f, t));
        return t * t * (3f - 2f * t);
    }

    private void step(float t) {
        float rise = smooth((t - 0.7f) / 1.6f);
        look.sun = rise;
        look.brightness = (0.55f + 0.45f * rise) * LogoView.easeOut(t / 1.2f);
        logo.built = Math.max(0f, Math.min(1f, (t - 0.25f) / 1.5f));
        logo.pulse = (t - 1.75f) / 1.1f;

        float gone = Math.max(0f, Math.min(1f, (t - LEAVE) / (END - LEAVE)));
        backdrop.setAlpha(1f - smooth(gone / 0.65f));
        // Out of sight, so the menu gets the graphics chip to itself.
        if (gone >= 0.65f) scene.run(false);
        float full = Ui.dp(getContext(), 132);
        float bigger = 1f + 2.6f * smooth(gone);
        logo.size = full * bigger;
        logo.centerX = getWidth() / 2f;
        // It gathers speed, and ends with its upper edge below the screen.
        float from = getHeight() * SUN, to = getHeight() + full * 3.6f * 0.55f;
        logo.centerY = from + (to - from) * gone * gone * gone;
        logo.invalidate();
        name.setAlpha(LogoView.easeOut((t - 1.3f) / 0.7f) * (1f - smooth(gone / 0.3f)));
        name.setTranslationY(getHeight() * 0.68f + (1f - LogoView.easeOut((t - 1.3f) / 0.7f)) * Ui.dp(getContext(), 18));

        if (t >= MENU && !shown) {
            shown = true;
            showMenu.run();
        }
    }

    /** Ends at once, with the menu shown. Safe to call more than once. */
    void close() {
        if (over) return;
        over = true;
        clock.cancel();
        scene.finish();
        if (!shown) showMenu.run();
        shown = true;
        if (getParent() != null) ((ViewGroup) getParent()).removeView(this);
        onOver.run();
    }
}
