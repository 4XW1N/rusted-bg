package app.rustedbg;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.ColorMatrix;
import android.graphics.ColorMatrixColorFilter;
import android.graphics.SurfaceTexture;
import android.view.Surface;
import android.view.TextureView;
import android.widget.FrameLayout;
import android.widget.ImageView;
import java.io.IOException;
import java.io.InputStream;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** A running scene inside the app. Its still picture shows until the first frame is ready. */
final class SceneView extends FrameLayout implements TextureView.SurfaceTextureListener {
    /** One picture for each scene and palette. Each takes about 1.5 MB, and only those in use are read. */
    private static final Map<String, Bitmap> STILLS = new ConcurrentHashMap<>();
    private static final ExecutorService READER = Executors.newSingleThreadExecutor();

    private final Stage stage;
    private final TextureView moving;
    private Surface surface;
    private Runnable ready;
    private boolean finished;

    SceneView(Context context, Look look, boolean still) {
        super(context);
        if (still) addView(still(context, look), new LayoutParams(-1, -1));
        stage = new Stage(context);
        stage.show(look);
        stage.onFirstFrame(() -> {
            fadeIn();
            if (ready != null) ready.run();
        });
        moving = new TextureView(context);
        moving.setAlpha(0f);
        moving.setSurfaceTextureListener(this);
        addView(moving, new LayoutParams(-1, -1));
    }

    /** The scene in the colours and brightness the user chose for it. */
    static ImageView still(Context context, Look look) {
        String name = look.scene.slug + "-" + look.palette;
        ImageView picture = new ImageView(context);
        picture.setScaleType(ImageView.ScaleType.CENTER_CROP);
        if (look.brightness != 1f) {
            ColorMatrix light = new ColorMatrix();
            light.setScale(look.brightness, look.brightness, look.brightness, 1f);
            picture.setColorFilter(new ColorMatrixColorFilter(light));
        }
        Bitmap known = STILLS.get(name);
        if (known != null) {
            picture.setImageBitmap(known);
            return picture;
        }
        Context app = context.getApplicationContext();
        READER.execute(() -> {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inPreferredConfig = Bitmap.Config.HARDWARE;
            try (InputStream in = app.getAssets().open("stills/" + name + ".webp")) {
                Bitmap read = BitmapFactory.decodeStream(in, null, options);
                if (read == null) return;
                STILLS.put(name, read);
                picture.post(() -> picture.setImageBitmap(read));
            } catch (IOException e) {
                // The name below it still says what it is.
            }
        });
        return picture;
    }

    private void fadeIn() {
        moving.animate().alpha(1f).setDuration(200);
    }

    void onReady(Runnable action) {
        ready = action;
    }

    void run(boolean value) {
        stage.setVisible(value);
    }

    /** The view cannot be used again afterwards. */
    void finish() {
        finished = true;
        stage.setVisible(false);
        // With a surface, the rest follows when the view leaves the window.
        if (surface == null) stage.finish();
    }

    @Override
    public void onSurfaceTextureAvailable(SurfaceTexture texture, int w, int h) {
        surface = new Surface(texture);
        stage.attach(surface, w, h);
    }

    @Override
    public void onSurfaceTextureSizeChanged(SurfaceTexture texture, int w, int h) {
        stage.attach(surface, w, h);
    }

    @Override
    public boolean onSurfaceTextureDestroyed(SurfaceTexture texture) {
        Surface old = surface;
        surface = null;
        stage.detach(() -> { old.release(); texture.release(); });
        if (finished) stage.finish();
        // Released above, once the last frame is done, so that the menu does not wait for it.
        return false;
    }

    @Override public void onSurfaceTextureUpdated(SurfaceTexture texture) {}
}
