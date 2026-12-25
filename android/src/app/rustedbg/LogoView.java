package app.rustedbg;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.View;

/** The logo with the movements of the Windows setup: facets that fly together, and a pulse. */
final class LogoView extends View {
    private static final float[][] CORNERS = {{32, 2}, {58, 17}, {58, 47}, {32, 62}, {6, 47}, {6, 17}};
    private static final float[] LETTER = {20, 16, 38, 16, 46, 23, 46, 31, 40, 36, 47, 47, 37.5f, 47, 31.5f, 37, 28, 37, 28, 47, 20, 47};
    private static final float[] HOLE = {28, 23.5f, 28, 30.5f, 36.5f, 30.5f, 38.5f, 28.7f, 38.5f, 25.2f, 36.5f, 23.5f};
    private static final int SHADE = 0xFFC9522A;

    /** Width of the logo's 64 unit square, in pixels, and where its middle is. */
    float size, centerX, centerY;
    /** 0 is scattered, 1 is complete. */
    float built = 1f;
    /** Runs from 0 to 1; nothing is drawn outside of that. */
    float pulse = -1f;

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path letter = new Path(), shape = new Path();

    LogoView(Context context) {
        super(context);
        letter.setFillType(Path.FillType.EVEN_ODD);
        polygon(letter, LETTER);
        polygon(letter, HOLE);
    }

    private static void polygon(Path path, float[] points) {
        path.moveTo(points[0], points[1]);
        for (int i = 2; i < points.length; i += 2) path.lineTo(points[i], points[i + 1]);
        path.close();
    }

    static float easeOut(float t) {
        float r = 1f - Math.max(0f, Math.min(1f, t));
        return 1f - r * r * r;
    }

    private void color(int color, float alpha) {
        paint.setColor(color);
        paint.setAlpha(Math.round(255 * Math.max(0f, Math.min(1f, alpha))));
    }

    @Override
    protected void onDraw(Canvas canvas) {
        canvas.save();
        canvas.translate(centerX, centerY);
        canvas.scale(size / 64f, size / 64f);
        if (pulse > 0f && pulse < 1f) {
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(1f);
            for (float delay : new float[] {0f, 0.16f}) {
                float t = Math.max(0f, (pulse - delay) / (1f - delay));
                float grow = 1f + 2.4f * easeOut(t);
                shape.rewind();
                for (int i = 0; i < 6; i++) {
                    float x = (CORNERS[i][0] - 32) * grow, y = (CORNERS[i][1] - 32) * grow;
                    if (i == 0) shape.moveTo(x, y); else shape.lineTo(x, y);
                }
                shape.close();
                color(Ui.TEXT, (1f - t) * 0.7f);
                canvas.drawPath(shape, paint);
            }
            paint.setStyle(Paint.Style.FILL);
        }
        // The last part of the way fades in the letter.
        float whole = Math.max(0f, Math.min(1f, (built - 0.82f) / 0.18f));
        for (int i = 0; i < 6; i++) {
            float t = easeOut((built - i * 0.055f) / 0.5f);
            if (t <= 0f) continue;
            float[] a = CORNERS[i], b = CORNERS[(i + 1) % 6];
            float ax = a[0] - 32, ay = a[1] - 32, bx = b[0] - 32, by = b[1] - 32;
            float mx = (ax + bx) / 3, my = (ay + by) / 3, length = (float) Math.hypot(mx, my);
            float away = (1f - t) * 126f;
            canvas.save();
            canvas.translate(mx / length * away, my / length * away);
            canvas.rotate((1f - t) * 126f, mx, my);
            shape.rewind();
            shape.moveTo(0, 0);
            shape.lineTo(ax, ay);
            shape.lineTo(bx, by);
            shape.close();
            color(i == 1 || i == 2 ? SHADE : Ui.ACCENT, t);
            // A thin edge of the same colour closes the seams between finished facets.
            paint.setStyle(whole > 0f ? Paint.Style.FILL_AND_STROKE : Paint.Style.FILL);
            paint.setStrokeWidth(0.3f);
            canvas.drawPath(shape, paint);
            paint.setStyle(Paint.Style.FILL);
            canvas.restore();
        }
        if (whole > 0f) {
            canvas.translate(-32, -32);
            color(Ui.BACKGROUND, whole);
            canvas.drawPath(letter, paint);
        }
        canvas.restore();
    }
}
