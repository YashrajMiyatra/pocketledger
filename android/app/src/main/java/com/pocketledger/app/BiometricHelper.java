package com.pocketledger.app;

import android.app.Activity;
import android.content.pm.PackageManager;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Build;
import android.os.CancellationSignal;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executor;
import java.util.concurrent.TimeUnit;

public final class BiometricHelper {
    private BiometricHelper() {}

    @SuppressWarnings("deprecation")
    public static String checkAvailability(Activity activity) {
        if (activity == null) {
            return "No active Android window.";
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            return "Requires Android 9+ for BiometricPrompt.";
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            BiometricManager manager = activity.getSystemService(BiometricManager.class);
            if (manager == null) {
                return "Biometric service unavailable.";
            }
            int status = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R
                    ? manager.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_WEAK)
                    : manager.canAuthenticate();
            if (status == BiometricManager.BIOMETRIC_SUCCESS) {
                return "OK";
            }
            if (status == BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED) {
                return "No fingerprint or face enrolled in Android Settings.";
            }
            return "Biometric hardware unavailable.";
        }
        if (activity.getPackageManager().hasSystemFeature(PackageManager.FEATURE_FINGERPRINT)) {
            return "OK";
        }
        return "Fingerprint hardware unavailable.";
    }

    public static String authenticateBlocking(Activity activity, String title, String subtitle) {
        String availability = checkAvailability(activity);
        if (!"OK".equals(availability)) {
            return availability;
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            return "Requires Android 9+ for BiometricPrompt.";
        }

        final CountDownLatch latch = new CountDownLatch(1);
        final String[] result = new String[] { "Biometric authentication timed out." };

        activity.runOnUiThread(() -> {
            try {
                Executor executor = activity.getMainExecutor();
                BiometricPrompt prompt = new BiometricPrompt.Builder(activity)
                        .setTitle(title)
                        .setSubtitle(subtitle)
                        .setNegativeButton("Use PIN", executor, (dialog, which) -> {
                            result[0] = "Use PIN selected.";
                            latch.countDown();
                        })
                        .build();

                prompt.authenticate(
                        new CancellationSignal(),
                        executor,
                        new BiometricPrompt.AuthenticationCallback() {
                            @Override
                            public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult authResult) {
                                result[0] = "OK";
                                latch.countDown();
                            }

                            @Override
                            public void onAuthenticationError(int errorCode, CharSequence errString) {
                                result[0] = errString != null && errString.length() > 0
                                        ? errString.toString()
                                        : "Authentication cancelled.";
                                latch.countDown();
                            }

                            @Override
                            public void onAuthenticationFailed() {
                                // Keep prompt open for retry
                            }
                        });
            } catch (Exception e) {
                result[0] = "Biometric error: " + e.getMessage();
                latch.countDown();
            }
        });

        try {
            if (!latch.await(60, TimeUnit.SECONDS)) {
                return "Biometric prompt timed out.";
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return "Biometric prompt interrupted.";
        }
        return result[0];
    }
}
