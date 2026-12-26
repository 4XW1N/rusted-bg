package app.rustedbg;

import android.content.Context;
import android.content.SharedPreferences;

/** What to draw: a scene with its adjustments, or a video of the user. */
final class Look {
    static final String FILE = "wallpaper";
    /** Set by the wallpaper while the chosen video cannot be played. */
    static final String VIDEO_STOPPED = "video-stopped";
    Scene scene;
    int palette;
    float speed, brightness, density;
    /** How far the sun of Neon Horizon has risen. Only the opening animation changes it. */
    float sun = 1f;
    /** Set when the wallpaper is a video. */
    String video;

    static Look of(Scene scene) {
        Look l = new Look();
        l.scene = scene;
        l.speed = scene.speed;
        l.brightness = scene.brightness;
        l.density = scene.density;
        return l;
    }

    static SharedPreferences store(Context context) {
        return context.getSharedPreferences(FILE, Context.MODE_PRIVATE);
    }

    /** The adjustments last used for a scene. */
    static Look load(Context context, Scene scene) {
        SharedPreferences p = store(context);
        Look l = of(scene);
        String k = scene.slug + ".";
        l.palette = Math.max(0, Math.min(p.getInt(k + "palette", 0), scene.palettes.size() - 1));
        l.speed = p.getFloat(k + "speed", l.speed);
        l.brightness = p.getFloat(k + "brightness", l.brightness);
        l.density = p.getFloat(k + "density", l.density);
        return l;
    }

    /** Back to how the scene was made. */
    void reset() {
        palette = 0;
        speed = scene.speed;
        brightness = scene.brightness;
        density = scene.density;
    }

    static Look current(Context context) {
        SharedPreferences p = store(context);
        Look l = load(context, Scene.find(context, p.getString("scene", "")));
        l.video = p.getString("video", null);
        return l;
    }

    void apply(Context context) {
        String k = scene.slug + ".";
        store(context).edit().putString("scene", scene.slug).remove("video").remove(VIDEO_STOPPED).putInt(k + "palette", palette)
            .putFloat(k + "speed", speed).putFloat(k + "brightness", brightness).putFloat(k + "density", density)
            .putLong("changed", System.nanoTime()).apply();
    }

    static void applyVideo(Context context, String uri) {
        store(context).edit().putString("video", uri).remove(VIDEO_STOPPED).putLong("changed", System.nanoTime()).apply();
    }
}
