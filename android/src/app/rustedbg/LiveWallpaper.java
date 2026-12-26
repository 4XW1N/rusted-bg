package app.rustedbg;

import android.content.SharedPreferences;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.service.wallpaper.WallpaperService;
import android.util.Log;
import android.view.SurfaceHolder;
import java.io.IOException;

/** The wallpaper itself. Android creates one engine for the home screen and one for its preview. */
public final class LiveWallpaper extends WallpaperService {
    private static final String TAG = "RustedBG";
    /** Attempts within the first seconds, before the scene takes over. */
    private static final int QUICK_TRIES = 4;
    /** A video that ran this long is working again. */
    private static final long STEADY_MS = 10_000;

    @Override
    public Engine onCreateEngine() {
        return new Screen();
    }

    private final class Screen extends Engine implements SharedPreferences.OnSharedPreferenceChangeListener {
        private Stage stage;
        private MediaPlayer player;
        private boolean ready;
        /** True while the stage, and not the video, owns the surface. */
        private boolean drawing;
        private int width, height;
        private int failures;
        private long lastTry;
        private final Handler main = new Handler(Looper.getMainLooper());
        private final Runnable retry = this::openVideo;
        private final Runnable steady = () -> { failures = 0; report(false); };

        @Override
        public void onCreate(SurfaceHolder holder) {
            super.onCreate(holder);
            stage = new Stage(LiveWallpaper.this);
            Look.store(LiveWallpaper.this).registerOnSharedPreferenceChangeListener(this);
        }

        @Override
        public void onSurfaceChanged(SurfaceHolder holder, int format, int w, int h) {
            super.onSurfaceChanged(holder, format, w, h);
            width = w;
            height = h;
            if (player == null) start();
        }

        /** Shows the chosen scene or video on the current surface. */
        private void start() {
            if (width == 0) return;
            failures = 0;
            stopVideo();
            if (Look.current(LiveWallpaper.this).video != null) openVideo(); else drawScene();
        }

        private void drawScene() {
            stage.show(Look.current(LiveWallpaper.this));
            stage.setVisible(isVisible());
            stage.attach(getSurfaceHolder().getSurface(), width, height);
            drawing = true;
        }

        /** What is on the screen stays there until the video is ready to replace it. */
        private void openVideo() {
            stopVideo();
            String uri = Look.current(LiveWallpaper.this).video;
            if (uri == null || width == 0) return;
            lastTry = SystemClock.elapsedRealtime();
            MediaPlayer next = new MediaPlayer();
            player = next;
            next.setOnPreparedListener(p -> { if (p == player) play(); });
            next.setOnErrorListener((p, what, extra) -> {
                Log.e(TAG, "the video stopped: " + what + ", " + extra);
                if (p == player) failed();
                return true;
            });
            try {
                next.setDataSource(LiveWallpaper.this, Uri.parse(uri));
                next.setVolume(0f, 0f);
                next.setLooping(true);
                next.prepareAsync();
            } catch (IOException | RuntimeException e) {
                Log.e(TAG, "cannot open the video", e);
                failed();
            }
        }

        private void play() {
            try {
                if (drawing) stage.detach();
                drawing = false;
                player.setSurface(getSurfaceHolder().getSurface());
                player.setVideoScalingMode(MediaPlayer.VIDEO_SCALING_MODE_SCALE_TO_FIT_WITH_CROPPING);
                // Started even when hidden, so that the first picture is there.
                player.start();
                if (!isVisible()) player.pause();
                ready = true;
                main.postDelayed(steady, STEADY_MS);
            } catch (RuntimeException e) {
                Log.e(TAG, "cannot play the video", e);
                failed();
            }
        }

        /**
         * Android ends a video whenever its media service restarts or another app needs the decoder, so
         * it is opened again. Only a video that keeps failing makes room for the scene, and even then it
         * is tried again from time to time.
         */
        private void failed() {
            stopVideo();
            failures++;
            long wait = 500L << (failures - 1);
            if (failures > QUICK_TRIES) {
                if (!drawing) drawScene();
                report(true);
                wait = Math.min(60_000L << Math.min(failures - QUICK_TRIES - 1, 5), 30 * 60_000L);
            }
            Log.i(TAG, "opening the video again in " + wait + " ms");
            main.postDelayed(retry, wait);
        }

        /** Tells the app whether the chosen video is really on the screen. */
        private void report(boolean stopped) {
            SharedPreferences store = Look.store(LiveWallpaper.this);
            if (!isPreview() && store.getBoolean(Look.VIDEO_STOPPED, false) != stopped) {
                store.edit().putBoolean(Look.VIDEO_STOPPED, stopped).apply();
            }
        }

        private void stopVideo() {
            main.removeCallbacks(retry);
            main.removeCallbacks(steady);
            if (player != null) player.release();
            player = null;
            ready = false;
        }

        @Override
        public void onVisibilityChanged(boolean visible) {
            if (drawing) stage.setVisible(visible);
            if (ready) {
                try {
                    if (visible) player.start(); else player.pause();
                } catch (IllegalStateException e) {
                    Log.e(TAG, "the video cannot go on", e);
                    failed();
                }
            } else if (visible && player == null && failures > 0 && SystemClock.elapsedRealtime() - lastTry > 5000) {
                openVideo();
            }
        }

        @Override
        public void onOffsetsChanged(float x, float y, float xStep, float yStep, int xPixels, int yPixels) {
            // Launchers without scrolling pages report a step of 0 or 1.
            stage.setPosition(xStep > 0f && xStep < 1f ? x : 0.5f);
        }

        @Override
        public void onSharedPreferenceChanged(SharedPreferences store, String key) {
            if ("changed".equals(key)) start();
        }

        @Override
        public void onSurfaceDestroyed(SurfaceHolder holder) {
            stopVideo();
            stage.detach();
            drawing = false;
            width = 0;
            super.onSurfaceDestroyed(holder);
        }

        @Override
        public void onDestroy() {
            Look.store(LiveWallpaper.this).unregisterOnSharedPreferenceChangeListener(this);
            stopVideo();
            stage.detach();
            stage.finish();
            super.onDestroy();
        }
    }
}
