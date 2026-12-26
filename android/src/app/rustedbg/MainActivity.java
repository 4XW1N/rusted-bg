package app.rustedbg;

import android.app.Activity;
import android.app.ActivityOptions;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Rect;
import android.graphics.drawable.GradientDrawable;
import android.media.MediaMetadataRetriever;
import android.net.Uri;
import android.os.Bundle;
import android.util.Log;
import android.view.Gravity;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import java.util.ArrayList;
import java.util.List;

/** The library: the current wallpaper running at the top, and every scene below it. */
public final class MainActivity extends Activity {
    private static final int PICK_VIDEO = 1;
    /** Height for each unit of width. Both columns of three add up to the same. */
    private static final float[] SHAPES = {1.5f, 1.25f, 1.25f, 1.5f, 1.5f, 1.5f};

    private FrameLayout root;
    private LinearLayout page;
    private ScrollView scroll;
    private Intro intro;
    private SceneView hero;
    /** What moves in when the menu appears, from top to bottom. */
    private final List<View> parts = new ArrayList<>();
    private String shownState;
    private View updateRow;
    private TextView updateTitle, updateHelp, versionHelp;
    private boolean resumed, scrolling;
    private final Runnable settled = () -> { scrolling = false; runHero(); };

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        root = new FrameLayout(this);
        LinearLayout menu = new LinearLayout(this);
        menu.setOrientation(LinearLayout.VERTICAL);
        int side = Ui.dp(this, 16);

        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        LogoView mark = new LogoView(this);
        mark.size = Ui.dp(this, 32);
        mark.centerX = mark.centerY = mark.size / 2;
        bar.addView(mark, new LinearLayout.LayoutParams(Ui.dp(this, 32), Ui.dp(this, 32)));
        TextView name = Ui.text(this, getString(R.string.app_name), 20, Ui.TEXT, true);
        name.setPadding(Ui.dp(this, 10), 0, 0, 0);
        bar.addView(name);
        menu.addView(bar);

        scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(page);
        scroll.setOnScrollChangeListener((v, x, y, oldX, oldY) -> {
            if (!scrolling) {
                scrolling = true;
                runHero();
            }
            scroll.removeCallbacks(settled);
            scroll.postDelayed(settled, 160);
        });
        menu.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1f));
        root.addView(menu, new FrameLayout.LayoutParams(-1, -1));

        root.setOnApplyWindowInsetsListener((v, insets) -> {
            int left = side + insets.getSystemWindowInsetLeft(), right = side + insets.getSystemWindowInsetRight();
            bar.setPadding(left, insets.getSystemWindowInsetTop() + Ui.dp(this, 10), right, Ui.dp(this, 12));
            page.setPadding(left, 0, right, side + insets.getSystemWindowInsetBottom());
            return insets;
        });
        Ui.fillScreen(this);
        setContentView(root);

        if (state == null && Ui.animates()) {
            menu.setVisibility(View.INVISIBLE);
            intro = new Intro(this, () -> {
                menu.setVisibility(View.VISIBLE);
                Ui.enter(bar, 0);
                for (int i = 0; i < parts.size(); i++) Ui.enter(parts.get(i), 60 + 70L * i);
            }, () -> {
                intro = null;
                runHero();
            });
            root.addView(intro, new FrameLayout.LayoutParams(-1, -1));
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        String state = Ui.active(this) + " " + Look.store(this).getLong("changed", 0)
            + " " + Look.store(this).getBoolean(Look.VIDEO_STOPPED, false);
        if (!state.equals(shownState)) fill();
        shownState = state;
        runHero();
        Update.listener = this::showUpdate;
        showUpdate();
        Update.checkInTime(this);
    }

    @Override
    protected void onPause() {
        resumed = false;
        runHero();
        Update.listener = null;
        super.onPause();
    }

    @Override
    protected void onStop() {
        // Leaving during the opening ends it, so that nothing runs in the background.
        Intro running = intro;
        if (running != null) running.close();
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        if (hero != null) hero.finish();
        super.onDestroy();
    }

    /** The live picture runs only while it can be seen, and rests while the page moves. */
    private void runHero() {
        if (hero != null) hero.run(resumed && !scrolling && intro == null && scroll.getScrollY() < ((View) hero.getParent()).getBottom());
    }

    private void fill() {
        if (hero != null) hero.finish();
        hero = null;
        page.removeAllViews();
        parts.clear();
        int gap = Ui.dp(this, 12);
        boolean active = Ui.active(this);
        Look current = Look.current(this);
        boolean video = active && current.video != null;

        View top = video ? videoHero(current.video) : sceneHero(current, active);
        page.addView(top, new LinearLayout.LayoutParams(-1, Ui.dp(this, 400)));
        parts.add(top);

        updateTitle = Ui.text(this, "", 15, Ui.TEXT, true);
        updateHelp = Ui.text(this, "", 13, Ui.MUTED, false);
        updateRow = row(R.drawable.download, updateTitle, updateHelp, v -> Update.install(this));
        addRow(updateRow, gap);

        TextView title = Ui.text(this, "Wallpapers", 18, Ui.TEXT, true);
        title.setPadding(0, gap * 2, 0, 0);
        page.addView(title);
        parts.add(title);

        LinearLayout grid = new LinearLayout(this);
        LinearLayout[] columns = new LinearLayout[getResources().getConfiguration().screenWidthDp >= 600 ? 3 : 2];
        for (int c = 0; c < columns.length; c++) {
            columns[c] = new LinearLayout(this);
            columns[c].setOrientation(LinearLayout.VERTICAL);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(0, -2, 1f);
            if (c > 0) at.leftMargin = gap;
            grid.addView(columns[c], at);
        }
        List<Scene> scenes = Scene.all(this);
        for (int i = 0; i < scenes.size(); i++) {
            Scene scene = scenes.get(i);
            View card = card(scene, SHAPES[i % SHAPES.length], active && !video && scene == current.scene);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
            at.topMargin = gap;
            columns[i % columns.length].addView(card, at);
            parts.add(card);
        }
        page.addView(grid);

        if (!video) {
            addRow(row(R.drawable.video, Ui.text(this, "Use your own video", 15, Ui.TEXT, true),
                Ui.text(this, "It loops without sound and fills the screen.", 13, Ui.MUTED, false), v -> pickVideo()), gap);
        }

        versionHelp = Ui.text(this, "", 13, Ui.MUTED, false);
        addRow(row(0, Ui.text(this, "Version " + Update.installed(this), 15, Ui.TEXT, true), versionHelp, v -> Update.check(this)), gap);
        showUpdate();
    }

    private void addRow(View row, int gap) {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.topMargin = gap;
        page.addView(row, at);
        parts.add(row);
    }

    private void showUpdate() {
        String title = null, help = "", version = "Tap to look for updates";
        switch (Update.state) {
            case CHECKING -> version = "Looking for updates\u2026";
            case CURRENT -> version = "This is the newest version";
            case CHECK_FAILED -> version = Update.problem;
            case AVAILABLE -> { title = "Update to " + Update.version; help = "Tap to download and install it"; }
            case DOWNLOADING -> { title = "Updating to " + Update.version; help = "Downloading, " + Update.percent + "%"; }
            case INSTALLING -> { title = "Installing " + Update.version; help = "If Android asks, allow it. Tap to try again"; }
            case FAILED -> { title = "Try the update again"; help = Update.problem; }
            default -> { }
        }
        updateRow.setVisibility(title == null ? View.GONE : View.VISIBLE);
        if (title != null) {
            updateTitle.setText(title);
            updateHelp.setText(help);
            version = "Version " + Update.version + " is available";
        }
        versionHelp.setText(version);
    }

    private FrameLayout rounded() {
        FrameLayout f = new FrameLayout(this);
        f.setBackground(Ui.box(this, Ui.SURFACE, 0, 12));
        f.setClipToOutline(true);
        return f;
    }

    private View sceneHero(Look look, boolean active) {
        FrameLayout frame = rounded();
        hero = new SceneView(this, look, true);
        frame.addView(hero, new FrameLayout.LayoutParams(-1, -1));
        heroText(frame, active ? "On your screen now" : "Ready to set", look.scene.name, "Customize", v -> open(frame, look.scene));
        frame.setOnClickListener(v -> open(frame, look.scene));
        frame.setContentDescription(look.scene.name);
        return frame;
    }

    private View videoHero(String uri) {
        FrameLayout frame = rounded();
        ImageView picture = new ImageView(this);
        picture.setScaleType(ImageView.ScaleType.CENTER_CROP);
        frame.addView(picture, new FrameLayout.LayoutParams(-1, -1));
        boolean stopped = Look.store(this).getBoolean(Look.VIDEO_STOPPED, false);
        heroText(frame, stopped ? "This video can't be played right now" : "On your screen now", "Your video", "Change video", v -> pickVideo());
        new Thread(() -> {
            MediaMetadataRetriever reader = new MediaMetadataRetriever();
            try {
                reader.setDataSource(this, Uri.parse(uri));
                Bitmap still = reader.getScaledFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 720, 1280);
                runOnUiThread(() -> picture.setImageBitmap(still));
            } catch (RuntimeException e) {
                Log.e("RustedBG", "no picture of the video", e);
            } finally {
                try { reader.release(); } catch (Exception e) { /* Nothing left to free. */ }
            }
        }).start();
        return frame;
    }

    private void heroText(FrameLayout frame, String status, String name, String action, View.OnClickListener run) {
        LinearLayout text = new LinearLayout(this);
        text.setGravity(Gravity.BOTTOM);
        int pad = Ui.dp(this, 16);
        text.setPadding(pad, pad * 5, pad, pad);
        text.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {0x00101115, 0xE6101115}));
        LinearLayout lines = new LinearLayout(this);
        lines.setOrientation(LinearLayout.VERTICAL);
        lines.addView(Ui.text(this, status, 14, Ui.TEXT, false));
        lines.addView(Ui.text(this, name, 28, Ui.TEXT, true));
        text.addView(lines, new LinearLayout.LayoutParams(0, -2, 1f));
        text.addView(Ui.button(this, action, true, run));
        frame.addView(text, new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM));
    }

    private View card(Scene scene, float shape, boolean used) {
        FrameLayout card = new FrameLayout(this) {
            @Override
            protected void onMeasure(int w, int h) {
                super.onMeasure(w, MeasureSpec.makeMeasureSpec(Math.round(MeasureSpec.getSize(w) * shape), MeasureSpec.EXACTLY));
            }
        };
        card.setBackground(Ui.box(this, Ui.SURFACE, 0, 12));
        card.setClipToOutline(true);
        card.addView(SceneView.still(this, Look.load(this, scene)), new FrameLayout.LayoutParams(-1, -1));
        TextView name = Ui.text(this, scene.name, 15, Ui.TEXT, true);
        int pad = Ui.dp(this, 12);
        name.setPadding(pad, pad * 3, pad, pad);
        name.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {0x00101115, 0xD9101115}));
        card.addView(name, new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM));
        card.setForeground(Ui.touchable(this, Ui.box(this, 0, used ? Ui.ACCENT : Ui.BORDER, 12)));
        card.setContentDescription(scene.name + (used ? ", in use" : ""));
        card.setOnClickListener(v -> open(card, scene));
        Ui.pressable(card);
        return card;
    }

    private View row(int picture, TextView title, TextView help, View.OnClickListener run) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        int pad = Ui.dp(this, 16);
        row.setPadding(pad, pad, pad, pad);
        row.setBackground(Ui.touchable(this, Ui.box(this, Ui.SURFACE, Ui.BORDER, 12)));
        if (picture != 0) {
            ImageView icon = new ImageView(this);
            icon.setImageResource(picture);
            row.addView(icon, new LinearLayout.LayoutParams(Ui.dp(this, 24), Ui.dp(this, 24)));
        }
        LinearLayout lines = new LinearLayout(this);
        lines.setOrientation(LinearLayout.VERTICAL);
        if (picture != 0) lines.setPadding(pad, 0, 0, 0);
        lines.addView(title);
        lines.addView(help);
        row.addView(lines, new LinearLayout.LayoutParams(0, -2, 1f));
        row.setOnClickListener(run);
        Ui.pressable(row);
        return row;
    }

    /** The page of a scene grows out of the picture that was tapped. */
    private void open(View from, Scene scene) {
        Rect seen = new Rect();
        from.getLocalVisibleRect(seen);
        startActivity(new Intent(this, DetailActivity.class).putExtra("scene", scene.slug),
            ActivityOptions.makeClipRevealAnimation(from, seen.left, seen.top, seen.width(), seen.height()).toBundle());
    }

    private void pickVideo() {
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("video/*")
            .addFlags(Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try {
            startActivityForResult(pick, PICK_VIDEO);
        } catch (ActivityNotFoundException e) {
            Toast.makeText(this, "No app on this phone can choose a video", Toast.LENGTH_LONG).show();
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        Uri uri = request == PICK_VIDEO && result == RESULT_OK && data != null ? data.getData() : null;
        if (uri == null) return;
        try {
            // Without this the wallpaper could not read the video after a restart.
            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch (SecurityException e) {
            Toast.makeText(this, "This video cannot be kept as a wallpaper. Copy it to the phone first.", Toast.LENGTH_LONG).show();
            return;
        }
        Look.applyVideo(this, uri.toString());
        if (Ui.useWallpaper(this)) Toast.makeText(this, "Your video is on your screen now", Toast.LENGTH_SHORT).show();
    }
}
