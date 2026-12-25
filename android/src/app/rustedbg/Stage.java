package app.rustedbg;

import android.content.Context;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLExt;
import android.opengl.EGLSurface;
import android.opengl.GLES30;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.util.Log;
import android.view.Surface;
import java.io.IOException;
import java.util.concurrent.CountDownLatch;

/** Animates a scene on a surface from its own thread. Nothing runs while it is hidden. */
final class Stage {
    private static final String TAG = "RustedBG";
    private static final int FRAME_MS = 33, SAVING_FRAME_MS = 66;
    /** From EGL_IMG_context_priority: menus and the launcher go first on the graphics chip. */
    private static final int PRIORITY_LEVEL = 0x3100, PRIORITY_LOW = 0x3103;
    /** A frame that takes longer than this on average is drawn smaller from then on. */
    private static final float BUDGET_MS = 14f;
    private static final int MEASURED_FRAMES = 12;
    /** The scenes need a moment to fill the picture, so they do not start at zero. */
    private static final float START = 42f;

    private final Context context;
    private final HandlerThread thread = new HandlerThread("wallpaper");
    private final Handler handler;
    private final Runnable frame = this::frame;

    // Everything below belongs to the thread.
    private EGLDisplay display = EGL14.EGL_NO_DISPLAY;
    private EGLContext egl = EGL14.EGL_NO_CONTEXT;
    private EGLSurface output = EGL14.EGL_NO_SURFACE;
    private EGLConfig config;
    private Painter painter;
    private Look look;
    private boolean visible;
    private int width, height, interval = FRAME_MS;
    private float time = START, shift, shiftGoal;
    private long last;
    /** The colours on screen, which glide to those of the chosen palette. */
    private final float[] colors = new float[12];
    private Runnable firstFrame;
    private int measured;
    private float spent;

    Stage(Context context) {
        this.context = context;
        thread.start();
        handler = new Handler(thread.getLooper());
    }

    /** Runs `action` on the main thread once the first picture is on its way to the screen. */
    void onFirstFrame(Runnable action) {
        handler.post(() -> firstFrame = action);
    }

    void show(Look next) {
        handler.post(() -> { look = next; redraw(); });
    }

    void setVisible(boolean value) {
        handler.post(() -> {
            if (visible == value) return;
            visible = value;
            last = 0;
            interval = context.getSystemService(PowerManager.class).isPowerSaveMode() ? SAVING_FRAME_MS : FRAME_MS;
            redraw();
        });
    }

    /** `position` runs from 0 on the first home screen to 1 on the last one. */
    void setPosition(float position) {
        handler.post(() -> shiftGoal = (0.5f - position) * 0.10f);
    }

    void attach(Surface surface, int w, int h) {
        handler.post(() -> {
            try {
                if (output == EGL14.EGL_NO_SURFACE) open(surface);
                width = w;
                height = h;
                redraw();
            } catch (RuntimeException e) {
                Log.e(TAG, "cannot draw on this surface", e);
                close();
            }
        });
    }

    /** Returns once the surface is no longer used, as Android requires. */
    void detach() {
        CountDownLatch done = new CountDownLatch(1);
        if (!handler.post(() -> { close(); done.countDown(); })) return;
        try {
            done.await();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    /** Lets go of the surface without making the caller wait, then runs `after`. */
    void detach(Runnable after) {
        if (!handler.post(() -> { close(); after.run(); })) after.run();
    }

    void finish() {
        handler.post(this::close);
        thread.quitSafely();
    }

    private void redraw() {
        handler.removeCallbacks(frame);
        if (visible && look != null && output != EGL14.EGL_NO_SURFACE) frame();
    }

    private void frame() {
        long now = SystemClock.uptimeMillis();
        handler.postAtTime(frame, now + interval);
        if (last != 0) time += Math.min(now - last, 200) / 1000f * look.speed;
        last = now;
        shift += (shiftGoal - shift) * 0.25f;
        try {
            boolean fresh = painter == null || painter.scene != look.scene;
            if (fresh) {
                if (painter != null) painter.release();
                painter = null;
                painter = new Painter(context, look.scene);
                measured = -2;
                spent = 0f;
            }
            int[][] palette = look.scene.palettes.get(look.palette);
            for (int i = 0; i < 12; i++) {
                float goal = palette[i / 3][i % 3] / 255f;
                colors[i] = fresh ? goal : colors[i] + (goal - colors[i]) * 0.22f;
            }
            long begun = System.nanoTime();
            painter.draw(look, colors, time, shift, width, height);
            GLES30.glFinish();
            measure((System.nanoTime() - begun) / 1e6f);
            if (!EGL14.eglSwapBuffers(display, output)) throw new IOException("swap failed: " + EGL14.eglGetError());
            if (firstFrame != null) new Handler(Looper.getMainLooper()).post(firstFrame);
            firstFrame = null;
        } catch (IOException e) {
            Log.e(TAG, "cannot draw " + look.scene.slug, e);
            handler.removeCallbacks(frame);
        }
    }

    /** The first frames of a scene include its preparation and do not count. */
    private void measure(float ms) {
        if (++measured <= 0) return;
        spent += ms;
        if (measured < MEASURED_FRAMES) return;
        float average = spent / measured;
        if (Log.isLoggable(TAG, Log.DEBUG)) Log.d(TAG, look.scene.slug + " " + average + " ms");
        if (average > BUDGET_MS && painter.lower()) Log.i(TAG, look.scene.slug + " took " + average + " ms, drawing it smaller");
        measured = 0;
        spent = 0f;
    }

    private void open(Surface surface) {
        display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
        int[] version = new int[2];
        check(EGL14.eglInitialize(display, version, 0, version, 1));
        int[] wanted = {
            EGL14.EGL_RENDERABLE_TYPE, EGLExt.EGL_OPENGL_ES3_BIT_KHR, EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8,
            EGL14.EGL_BLUE_SIZE, 8, EGL14.EGL_NONE};
        EGLConfig[] found = new EGLConfig[1];
        int[] count = new int[1];
        check(EGL14.eglChooseConfig(display, wanted, 0, found, 0, 1, count, 0) && count[0] > 0);
        config = found[0];
        String extensions = EGL14.eglQueryString(display, EGL14.EGL_EXTENSIONS);
        boolean yields = extensions != null && extensions.contains("EGL_IMG_context_priority");
        egl = EGL14.eglCreateContext(display, config, EGL14.EGL_NO_CONTEXT, yields
            ? new int[] {EGL14.EGL_CONTEXT_CLIENT_VERSION, 3, PRIORITY_LEVEL, PRIORITY_LOW, EGL14.EGL_NONE}
            : new int[] {EGL14.EGL_CONTEXT_CLIENT_VERSION, 3, EGL14.EGL_NONE}, 0);
        check(egl != EGL14.EGL_NO_CONTEXT);
        output = EGL14.eglCreateWindowSurface(display, config, surface, new int[] {EGL14.EGL_NONE}, 0);
        check(output != EGL14.EGL_NO_SURFACE);
        check(EGL14.eglMakeCurrent(display, output, output, egl));
    }

    private static void check(boolean ok) {
        if (!ok) throw new IllegalStateException("EGL error " + EGL14.eglGetError());
    }

    private void close() {
        handler.removeCallbacks(frame);
        if (display == EGL14.EGL_NO_DISPLAY) return;
        if (painter != null) painter.release();
        painter = null;
        EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT);
        if (output != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, output);
        if (egl != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, egl);
        EGL14.eglReleaseThread();
        output = EGL14.EGL_NO_SURFACE;
        egl = EGL14.EGL_NO_CONTEXT;
        display = EGL14.EGL_NO_DISPLAY;
    }
}
