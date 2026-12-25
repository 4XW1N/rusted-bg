package app.rustedbg;

import android.content.Context;
import android.opengl.GLES30;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;

/** Draws one scene with OpenGL ES. Lives on the thread that owns the context. */
final class Painter {
    /** The picture is drawn this wide and then enlarged. A phone that cannot keep up moves down the list. */
    private static final int[] SHORT_SIDES = {540, 432, 360};
    private int quality;
    private static final int UNIFORM_BYTES = 96;

    final Scene scene;
    private static byte[] noise;
    private final int program, uniforms, table;
    private final int[] target = new int[2];
    private int targetWidth, targetHeight;
    private final ByteBuffer data = ByteBuffer.allocateDirect(UNIFORM_BYTES).order(ByteOrder.nativeOrder());

    Painter(Context context, Scene scene) throws IOException {
        this.scene = scene;
        program = GLES30.glCreateProgram();
        int vertex = compile(GLES30.GL_VERTEX_SHADER, Scene.read(context, "shaders/" + scene.slug + ".vert"));
        int fragment = compile(GLES30.GL_FRAGMENT_SHADER, Scene.read(context, "shaders/" + scene.slug + ".frag"));
        GLES30.glAttachShader(program, vertex);
        GLES30.glAttachShader(program, fragment);
        GLES30.glLinkProgram(program);
        int[] ok = new int[1];
        GLES30.glGetProgramiv(program, GLES30.GL_LINK_STATUS, ok, 0);
        if (ok[0] == 0) throw new IOException(scene.slug + ": " + GLES30.glGetProgramInfoLog(program));
        GLES30.glDeleteShader(vertex);
        GLES30.glDeleteShader(fragment);
        int[] buffer = new int[1];
        GLES30.glGenBuffers(1, buffer, 0);
        uniforms = buffer[0];
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, uniforms);
        GLES30.glBufferData(GLES30.GL_UNIFORM_BUFFER, UNIFORM_BYTES, null, GLES30.GL_DYNAMIC_DRAW);
        GLES30.glUniformBlockBinding(program, GLES30.glGetUniformBlockIndex(program, scene.block), 0);
        GLES30.glGenTextures(1, buffer, 0);
        table = buffer[0];
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, table);
        GLES30.glTexImage2D(GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA8, 256, 256, 0, GLES30.GL_RGBA, GLES30.GL_UNSIGNED_BYTE, ByteBuffer.wrap(noise()));
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_NEAREST);
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_NEAREST);
    }

    /** Same formula as hash21 in common.wgsl. */
    private static float hash(float x, float y) {
        float a = fract(x * 0.1031f), b = fract(y * 0.1031f);
        float d = a * (b + 33.33f) + b * (a + 33.33f) + a * (a + 33.33f);
        return fract((a + d + b + d) * (a + d));
    }

    private static float fract(float v) {
        return v - (float) Math.floor(v);
    }

    /** The hashes of cells -128 to 127, each texel holding the four corners of its cell. */
    private static synchronized byte[] noise() {
        if (noise != null) return noise;
        byte[] corner = new byte[256 * 256];
        for (int y = 0; y < 256; y++) for (int x = 0; x < 256; x++) corner[y * 256 + x] = (byte) Math.round(hash((byte) x, (byte) y) * 255f);
        byte[] cells = new byte[256 * 256 * 4];
        for (int i = 0; i < corner.length; i++) {
            int x = i & 255, y = i >> 8, right = (x + 1) & 255, up = ((y + 1) & 255) * 256;
            cells[i * 4] = corner[i];
            cells[i * 4 + 1] = corner[y * 256 + right];
            cells[i * 4 + 2] = corner[up + x];
            cells[i * 4 + 3] = corner[up + right];
        }
        return noise = cells;
    }

    private static int compile(int kind, String source) throws IOException {
        int shader = GLES30.glCreateShader(kind);
        GLES30.glShaderSource(shader, source);
        GLES30.glCompileShader(shader);
        int[] ok = new int[1];
        GLES30.glGetShaderiv(shader, GLES30.GL_COMPILE_STATUS, ok, 0);
        if (ok[0] == 0) throw new IOException(GLES30.glGetShaderInfoLog(shader));
        return shader;
    }

    /** `shift` moves the scene sideways while the user swipes between home screens. */
    void draw(Look look, float[] colors, float time, float shift, int width, int height) {
        float reduce = Math.min(1f, SHORT_SIDES[quality] / (float) Math.min(width, height));
        int w = Math.max(1, Math.round(width * reduce)), h = Math.max(1, Math.round(height * reduce));
        boolean enlarge = reduce < 1f;
        if (enlarge) prepareTarget(w, h);

        data.clear();
        data.putFloat(w).putFloat(h).putFloat(time).putFloat(look.brightness);
        data.putFloat(shift).putFloat(0f).putFloat(1f).putFloat(look.density);
        for (int i = 0; i < 4; i++) {
            data.putFloat(colors[i * 3]).putFloat(colors[i * 3 + 1]).putFloat(colors[i * 3 + 2]).putFloat(i == 3 ? look.sun : 1f);
        }
        data.flip();
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, uniforms);
        GLES30.glBufferSubData(GLES30.GL_UNIFORM_BUFFER, 0, UNIFORM_BYTES, data);
        GLES30.glBindBufferBase(GLES30.GL_UNIFORM_BUFFER, 0, uniforms);

        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, enlarge ? target[0] : 0);
        GLES30.glViewport(0, 0, w, h);
        GLES30.glUseProgram(program);
        GLES30.glActiveTexture(GLES30.GL_TEXTURE0);
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, table);
        GLES30.glDrawArrays(GLES30.GL_TRIANGLES, 0, 3);
        if (enlarge) {
            GLES30.glBindFramebuffer(GLES30.GL_READ_FRAMEBUFFER, target[0]);
            GLES30.glBindFramebuffer(GLES30.GL_DRAW_FRAMEBUFFER, 0);
            GLES30.glBlitFramebuffer(0, 0, w, h, 0, 0, width, height, GLES30.GL_COLOR_BUFFER_BIT, GLES30.GL_LINEAR);
        }
    }

    /** False when the picture is already as small as it gets. */
    boolean lower() {
        if (quality == SHORT_SIDES.length - 1) return false;
        quality++;
        return true;
    }

    private void prepareTarget(int w, int h) {
        if (w == targetWidth && h == targetHeight) return;
        if (target[0] != 0) {
            GLES30.glDeleteFramebuffers(1, target, 0);
            GLES30.glDeleteRenderbuffers(1, target, 1);
        }
        GLES30.glGenFramebuffers(1, target, 0);
        GLES30.glGenRenderbuffers(1, target, 1);
        GLES30.glBindRenderbuffer(GLES30.GL_RENDERBUFFER, target[1]);
        GLES30.glRenderbufferStorage(GLES30.GL_RENDERBUFFER, GLES30.GL_RGBA8, w, h);
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, target[0]);
        GLES30.glFramebufferRenderbuffer(GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0, GLES30.GL_RENDERBUFFER, target[1]);
        targetWidth = w;
        targetHeight = h;
    }

    void release() {
        GLES30.glDeleteProgram(program);
        GLES30.glDeleteBuffers(1, new int[] {uniforms}, 0);
        GLES30.glDeleteTextures(1, new int[] {table}, 0);
        if (target[0] != 0) {
            GLES30.glDeleteFramebuffers(1, target, 0);
            GLES30.glDeleteRenderbuffers(1, target, 1);
        }
    }
}
