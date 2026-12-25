package app.rustedbg;

import android.content.SharedPreferences;
import android.media.MediaPlayer;
import android.net.Uri;
import android.service.wallpaper.WallpaperService;
import android.util.Log;
import android.view.SurfaceHolder;
import java.io.IOException;

/** The wallpaper itself. Android creates one engine for the home screen and one for its preview. */
public final class LiveWallpaper extends WallpaperService {
    @Override
    public Engine onCreateEngine() {
        return new Screen();
    }

    private final class Screen extends Engine implements SharedPreferences.OnSharedPreferenceChangeListener {
        private Stage stage;
        private MediaPlayer player;
        private boolean ready;
        private int width, height;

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
            Look look = Look.current(LiveWallpaper.this);
            stopVideo();
            if (look.video != null) {
                stage.detach();
                if (startVideo(look.video)) return;
            }
            stage.show(look);
            stage.setVisible(isVisible());
            stage.attach(getSurfaceHolder().getSurface(), width, height);
        }

        private boolean startVideo(String uri) {
            MediaPlayer next = new MediaPlayer();
            try {
                next.setDataSource(LiveWallpaper.this, Uri.parse(uri));
                next.setSurface(getSurfaceHolder().getSurface());
                next.setVolume(0f, 0f);
                next.setLooping(true);
                next.setOnPreparedListener(p -> {
                    p.setVideoScalingMode(MediaPlayer.VIDEO_SCALING_MODE_SCALE_TO_FIT_WITH_CROPPING);
                    ready = true;
                    // Started even when hidden, so that the first picture is there.
                    p.start();
                    if (!isVisible()) p.pause();
                });
                next.setOnErrorListener((p, what, extra) -> {
                    Log.e("RustedBG", "the video stopped: " + what + ", " + extra);
                    fallBack();
                    return true;
                });
                next.prepareAsync();
                player = next;
                return true;
            } catch (IOException | SecurityException | IllegalArgumentException e) {
                Log.e("RustedBG", "cannot open the video", e);
                next.release();
                return false;
            }
        }

        /** A deleted or damaged video must not leave a black screen. */
        private void fallBack() {
            stopVideo();
            Look look = Look.current(LiveWallpaper.this);
            stage.show(look);
            stage.setVisible(isVisible());
            stage.attach(getSurfaceHolder().getSurface(), width, height);
        }

        private void stopVideo() {
            if (player != null) player.release();
            player = null;
            ready = false;
        }

        @Override
        public void onVisibilityChanged(boolean visible) {
            if (player == null) {
                stage.setVisible(visible);
            } else if (ready) {
                if (visible) player.start(); else player.pause();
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
