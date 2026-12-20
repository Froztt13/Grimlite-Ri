package com.grimlite.ri

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Process

/**
 * Lightweight translucent trampoline running in a dedicated `:restart` process so
 * [MainActivity.restartApp] can kill the main OS process and relaunch [MainActivity] with
 * a completely fresh Vulkan / GLES / CPU 2D driver state without violating Android 10+
 * background activity launch restrictions.
 */
class RestartActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val mainPid = intent.getIntExtra(EXTRA_MAIN_PID, -1)
        val relaunchIntent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(EXTRA_RELAUNCH_INTENT, Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(EXTRA_RELAUNCH_INTENT)
        }

        if (mainPid > 0 && mainPid != Process.myPid()) {
            Process.killProcess(mainPid)
        }

        val target = relaunchIntent
            ?: packageManager.getLaunchIntentForPackage(packageName)?.let {
                Intent.makeRestartActivityTask(it.component)
            }
            ?: Intent(this, MainActivity::class.java).addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK,
            )

        startActivity(target)
        finish()
        Runtime.getRuntime().exit(0)
    }

    companion object {
        private const val EXTRA_MAIN_PID = "grimlite_restart_main_pid"
        private const val EXTRA_RELAUNCH_INTENT = "grimlite_restart_relaunch_intent"

        fun trigger(context: Context) {
            val launchComponent = context.packageManager
                .getLaunchIntentForPackage(context.packageName)
                ?.component
            val relaunchIntent = if (launchComponent != null) {
                Intent.makeRestartActivityTask(launchComponent)
            } else {
                Intent(context, MainActivity::class.java).addFlags(
                    Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK,
                )
            }

            val trampoline = Intent(context, RestartActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION)
                putExtra(EXTRA_MAIN_PID, Process.myPid())
                putExtra(EXTRA_RELAUNCH_INTENT, relaunchIntent)
            }
            context.startActivity(trampoline)
        }
    }
}
