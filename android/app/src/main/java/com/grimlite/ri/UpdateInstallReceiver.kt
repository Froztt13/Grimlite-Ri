package com.grimlite.ri

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log

/**
 * Receives asynchronous status callbacks from Android's [PackageInstaller] for in-app APK updates.
 */
class UpdateInstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val status = intent.getIntExtra(
            PackageInstaller.EXTRA_STATUS,
            PackageInstaller.STATUS_FAILURE,
        )
        val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)

        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirmIntent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                if (confirmIntent != null) {
                    MainActivity.launchInstallerConfirm(context, confirmIntent)
                } else {
                    Log.w(TAG, "PackageInstaller requested user action without confirm intent")
                    MainActivity.nativeOnUpdateInstallResult(
                        false,
                        "Android installer did not provide a confirmation dialog.",
                    )
                }
            }

            PackageInstaller.STATUS_SUCCESS -> {
                Log.i(TAG, "In-app APK update installed successfully")
                MainActivity.nativeOnUpdateInstallResult(true, null)
            }

            PackageInstaller.STATUS_FAILURE_ABORTED -> {
                Log.i(TAG, "In-app APK update cancelled by user")
                // Empty message signals user cancellation so the UI dismisses cleanly.
                MainActivity.nativeOnUpdateInstallResult(false, "")
            }

            else -> {
                val detail = message?.takeIf { it.isNotBlank() }
                    ?: "Android package installer failed (status $status)."
                Log.w(TAG, "In-app APK update failed (status=$status): $detail")
                MainActivity.nativeOnUpdateInstallResult(false, detail)
            }
        }
    }

    companion object {
        private const val TAG = "GrimliteRi"
    }
}
