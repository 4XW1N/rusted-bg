package app.rustedbg;

import android.content.Context;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** One built-in wallpaper, as exported from the desktop sources. */
final class Scene {
    String slug, name, description, block, densityLabel;
    float speed, brightness, density;
    final List<String> paletteNames = new ArrayList<>();
    /** Four colours of three channels for each palette. */
    final List<int[][]> palettes = new ArrayList<>();

    private static List<Scene> all;

    static synchronized List<Scene> all(Context context) {
        if (all != null) return all;
        List<Scene> list = new ArrayList<>();
        try {
            JSONArray items = new JSONArray(read(context, "wallpapers.json"));
            for (int i = 0; i < items.length(); i++) {
                JSONObject o = items.getJSONObject(i);
                Scene s = new Scene();
                s.slug = o.getString("slug");
                s.name = o.getString("name");
                s.description = o.getString("description");
                s.block = o.getString("block");
                s.densityLabel = o.isNull("density_label") ? null : o.getString("density_label");
                s.speed = (float) o.getDouble("speed");
                s.brightness = (float) o.getDouble("brightness");
                s.density = (float) o.getDouble("density");
                JSONArray palettes = o.getJSONArray("palettes");
                for (int p = 0; p < palettes.length(); p++) {
                    s.paletteNames.add(palettes.getJSONObject(p).getString("name"));
                    JSONArray colors = palettes.getJSONObject(p).getJSONArray("colors");
                    int[][] palette = new int[4][3];
                    for (int c = 0; c < 4; c++) for (int k = 0; k < 3; k++) palette[c][k] = colors.getJSONArray(c).getInt(k);
                    s.palettes.add(palette);
                }
                list.add(s);
            }
        } catch (IOException | JSONException e) {
            throw new IllegalStateException("the wallpaper list in the app is damaged", e);
        }
        return all = list;
    }

    static Scene find(Context context, String slug) {
        for (Scene s : all(context)) if (s.slug.equals(slug)) return s;
        return all(context).get(0);
    }

    static String read(Context context, String path) throws IOException {
        try (InputStream in = context.getAssets().open(path)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[8192];
            for (int n; (n = in.read(buffer)) > 0; ) out.write(buffer, 0, n);
            return new String(out.toByteArray(), StandardCharsets.UTF_8);
        }
    }
}
