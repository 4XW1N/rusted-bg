package app.rustedbg;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;
import java.io.ByteArrayOutputStream;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Finds a newer release on GitHub, downloads it, checks it, and hands it to Android to install. Used on the main thread. */
public final class Update extends BroadcastReceiver {
    enum State { UNKNOWN, CHECKING, CURRENT, CHECK_FAILED, AVAILABLE, DOWNLOADING, INSTALLING, FAILED }

    private static final String TAG = "RustedBG", FILE = "rusted-bg.apk";
    private static final long EVERY_MS = 6 * 3600_000L;
    private static final int MAX_ANSWER = 1 << 20;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    static State state = State.UNKNOWN;
    /** The version on offer, the share downloaded, and what went wrong. */
    static String version = "", problem = "";
    static int percent;
    /** Told about every change while the menu is open. */
    static Runnable listener;

    private static String url, sha256;
    private static long size, checked;

    /** For Android, which creates the receiver by itself. */
    public Update() {}

    private static void set(State next) {
        state = next;
        if (listener != null) listener.run();
    }

    private static void fail(State next, String text, Exception e) {
        Log.w(TAG, text, e);
        MAIN.post(() -> { problem = text; set(next); });
    }

    static String installed(Context c) {
        try {
            return c.getPackageManager().getPackageInfo(c.getPackageName(), 0).versionName;
        } catch (PackageManager.NameNotFoundException e) {
            throw new IllegalStateException(e);
        }
    }

    static void checkInTime(Context c) {
        boolean idle = state == State.UNKNOWN || state == State.CURRENT || state == State.CHECK_FAILED;
        if (idle && (checked == 0 || SystemClock.elapsedRealtime() - checked > EVERY_MS)) check(c);
    }

    static void check(Context context) {
        if (state == State.CHECKING || state == State.DOWNLOADING) return;
        Context c = context.getApplicationContext();
        checked = SystemClock.elapsedRealtime();
        set(State.CHECKING);
        new Thread(() -> {
            try {
                JSONObject release = new JSONObject(read(c, c.getString(R.string.update_url)));
                String name = release.getString("tag_name").replaceFirst("^v", "");
                JSONObject file = null;
                JSONArray files = release.getJSONArray("assets");
                for (int i = 0; i < files.length(); i++) {
                    if (FILE.equals(files.getJSONObject(i).getString("name"))) file = files.getJSONObject(i);
                }
                String digest = file == null ? "" : file.optString("digest");
                boolean offer = !release.optBoolean("draft") && !release.optBoolean("prerelease") && newer(name, installed(c))
                    && digest.matches("sha256:[0-9a-fA-F]{64}") && !digest.substring(7).equalsIgnoreCase(own(c));
                String from = offer ? file.getString("browser_download_url") : null;
                long bytes = offer ? file.getLong("size") : 0;
                MAIN.post(() -> {
                    if (offer) {
                        version = name;
                        url = from;
                        sha256 = digest.substring(7);
                        size = bytes;
                    }
                    set(offer ? State.AVAILABLE : State.CURRENT);
                });
            } catch (IOException e) {
                fail(State.CHECK_FAILED, "Could not reach GitHub. Check your connection", e);
            } catch (JSONException | RuntimeException e) {
                fail(State.CHECK_FAILED, "GitHub did not give a usable answer. Try again later", e);
            }
        }).start();
    }

    /** True when a is a later version than b. Anything but numbers and dots is never newer. */
    static boolean newer(String a, String b) {
        if (!a.matches("\\d{1,6}(\\.\\d{1,6}){0,3}") || !b.matches("\\d{1,6}(\\.\\d{1,6}){0,3}")) return false;
        String[] x = a.split("\\."), y = b.split("\\.");
        for (int i = 0; i < Math.max(x.length, y.length); i++) {
            int p = i < x.length ? Integer.parseInt(x[i]) : 0, q = i < y.length ? Integer.parseInt(y[i]) : 0;
            if (p != q) return p > q;
        }
        return false;
    }

    /** Downloads straight into an install session. Nothing is installed unless the checksum is right. */
    static void install(Context context) {
        if (url == null || state == State.DOWNLOADING || state == State.CHECKING) return;
        Context c = context.getApplicationContext();
        String from = url, expected = sha256;
        long total = size;
        percent = 0;
        set(State.DOWNLOADING);
        new Thread(() -> {
            PackageInstaller installer = c.getPackageManager().getPackageInstaller();
            int id = -1;
            try {
                // Left over from an attempt that was never answered.
                for (PackageInstaller.SessionInfo old : installer.getMySessions()) {
                    try { installer.abandonSession(old.getSessionId()); } catch (RuntimeException e) { Log.w(TAG, "old session", e); }
                }
                PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                params.setAppPackageName(c.getPackageName());
                params.setSize(total);
                // From Android 12 an app may update itself without another question.
                if (Build.VERSION.SDK_INT >= 31) params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
                id = installer.createSession(params);
                int session = id;
                try (PackageInstaller.Session s = installer.openSession(id)) {
                    MessageDigest hash = MessageDigest.getInstance("SHA-256");
                    HttpURLConnection link = open(c, from);
                    try (InputStream in = link.getInputStream(); OutputStream out = s.openWrite("app", 0, total)) {
                        byte[] part = new byte[1 << 16];
                        long done = 0;
                        for (int n; (n = in.read(part)) > 0; ) {
                            done += n;
                            if (done > total) throw new IOException("longer than announced");
                            out.write(part, 0, n);
                            hash.update(part, 0, n);
                            int now = (int) (done * 100 / total);
                            MAIN.post(() -> { if (percent != now && state == State.DOWNLOADING) { percent = now; set(state); } });
                        }
                        s.fsync(out);
                    } finally {
                        link.disconnect();
                    }
                    if (!hex(hash.digest()).equalsIgnoreCase(expected)) {
                        installer.abandonSession(id);
                        fail(State.FAILED, "The download was damaged. Try again", null);
                        return;
                    }
                    MAIN.post(() -> set(State.INSTALLING));
                    // Android fills in the result, so the intent must be changeable.
                    int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
                    s.commit(PendingIntent.getBroadcast(c, session, new Intent(c, Update.class), flags).getIntentSender());
                }
            } catch (IOException | RuntimeException | NoSuchAlgorithmException e) {
                if (id != -1) try { installer.abandonSession(id); } catch (RuntimeException gone) { /* Already closed. */ }
                fail(State.FAILED, "The download stopped. Try again", e);
            }
        }).start();
    }

    /** Android's answer to the installation. */
    @Override
    public void onReceive(Context c, Intent answer) {
        int status = answer.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent ask = answer.getParcelableExtra(Intent.EXTRA_INTENT);
            if (ask != null) c.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } else if (status == PackageInstaller.STATUS_FAILURE_ABORTED) {
            set(url == null ? State.UNKNOWN : State.AVAILABLE);
        } else if (status != PackageInstaller.STATUS_SUCCESS) {
            Log.w(TAG, "not installed: " + status + ", " + answer.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
            problem = status == PackageInstaller.STATUS_FAILURE_STORAGE ? "There is not enough free space" : "Android could not install the update";
            set(State.FAILED);
        }
    }

    private static HttpURLConnection open(Context c, String address) throws IOException {
        // Only a test build has an address without https.
        if (!address.startsWith("https://") && c.getString(R.string.update_url).startsWith("https://")) throw new IOException("not https");
        HttpURLConnection link = (HttpURLConnection) new URL(address).openConnection();
        link.setConnectTimeout(15_000);
        link.setReadTimeout(30_000);
        link.setRequestProperty("User-Agent", "rusted-bg");
        if (link.getResponseCode() != 200) {
            int code = link.getResponseCode();
            link.disconnect();
            throw new IOException("answer " + code);
        }
        return link;
    }

    private static String read(Context c, String address) throws IOException {
        HttpURLConnection link = open(c, address);
        try (InputStream in = link.getInputStream()) {
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            byte[] part = new byte[1 << 14];
            for (int n; (n = in.read(part)) > 0; ) {
                all.write(part, 0, n);
                if (all.size() > MAX_ANSWER) throw new IOException("answer too long");
            }
            return all.toString("UTF-8");
        } finally {
            link.disconnect();
        }
    }

    /** The checksum of the installed APK, so that the same file is never offered as an update. */
    private static String own(Context c) throws IOException {
        try (InputStream in = new FileInputStream(c.getPackageCodePath())) {
            MessageDigest hash = MessageDigest.getInstance("SHA-256");
            byte[] part = new byte[1 << 16];
            for (int n; (n = in.read(part)) > 0; ) hash.update(part, 0, n);
            return hex(hash.digest());
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    private static String hex(byte[] bytes) {
        StringBuilder text = new StringBuilder();
        for (byte b : bytes) text.append(String.format("%02x", b));
        return text.toString();
    }
}
