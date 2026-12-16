package com.pocketledger.app;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Intent;
import android.content.res.Configuration;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;

public final class ExportHelper {
    private ExportHelper() {}

    public static String isSystemDarkMode(Activity activity) {
        if (activity == null) {
            return "LIGHT";
        }
        int nightFlags = activity.getResources().getConfiguration().uiMode
                & Configuration.UI_MODE_NIGHT_MASK;
        return nightFlags == Configuration.UI_MODE_NIGHT_YES ? "DARK" : "LIGHT";
    }

    public static String shareAndSaveCsv(Activity activity, String fileName, String csvContent) {
        return shareAndSaveFile(activity, fileName, "text/csv", csvContent);
    }

    public static String shareAndSaveFile(Activity activity, String fileName, String mimeType, String content) {
        if (activity == null) {
            return "Exported internally (no active Android window).";
        }
        try {
            Uri savedUri = null;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                ContentResolver resolver = activity.getContentResolver();
                ContentValues values = new ContentValues();
                values.put(MediaStore.MediaColumns.DISPLAY_NAME, fileName);
                values.put(MediaStore.MediaColumns.MIME_TYPE, mimeType);
                values.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/PocketLedger");
                Uri collection = MediaStore.Downloads.EXTERNAL_CONTENT_URI;
                savedUri = resolver.insert(collection, values);
                if (savedUri != null) {
                    try (OutputStream out = resolver.openOutputStream(savedUri)) {
                        if (out != null) {
                            out.write(content.getBytes(StandardCharsets.UTF_8));
                        }
                    }
                }
            }

            final Uri shareUri = savedUri;
            activity.runOnUiThread(() -> {
                Intent sendIntent = new Intent(Intent.ACTION_SEND);
                sendIntent.putExtra(Intent.EXTRA_SUBJECT, fileName);
                if (shareUri != null) {
                    sendIntent.setType(mimeType);
                    sendIntent.putExtra(Intent.EXTRA_STREAM, shareUri);
                    sendIntent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                } else {
                    sendIntent.setType("text/plain");
                    sendIntent.putExtra(Intent.EXTRA_TEXT, content);
                }
                Intent chooser = Intent.createChooser(sendIntent, "Export " + fileName);
                activity.startActivity(chooser);
            });

            if (savedUri != null) {
                return "Saved to Downloads/PocketLedger & opened Share Sheet.";
            }
            return "Opened Share Sheet.";
        } catch (Exception e) {
            return "Saved internally (share unavailable: " + e.getMessage() + ")";
        }
    }
}
