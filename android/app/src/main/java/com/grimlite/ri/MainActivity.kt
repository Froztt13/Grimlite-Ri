package com.grimlite.ri

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.app.GameManager
import android.app.GameState
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.hardware.display.DisplayManager
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.provider.Settings
import android.util.Log
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.WindowManager
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.androidgamesdk.GameActivity
import java.io.File
import java.security.MessageDigest
import kotlin.concurrent.thread
import kotlin.math.roundToInt

class MainActivity : GameActivity() {
    @Volatile
    private var pendingTabId: Long = 0L

    @Volatile
    private var pendingKind: Int = 0

    @Volatile
    private var pendingSaveContent: String = ""

    @Volatile
    private var pendingUpdateApkPath: String? = null

    private var lastReportedGameMode: Int = Int.MIN_VALUE

    private var notifPromptedThisSession: Boolean = false
    private var batteryPromptedThisSession: Boolean = false
    private var awaitingInternalActivityResult: Boolean = false

    private val notificationPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            awaitingInternalActivityResult = false
            if (granted) {
                GrimliteService.refreshNotification()
            }
            checkPermissionsAndBattery()
        }

    private val notificationSettingsLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
            awaitingInternalActivityResult = false
            if (isNotificationEnabled()) {
                GrimliteService.refreshNotification()
            }
            checkPermissionsAndBattery()
        }

    private val batteryOptimizationLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
            awaitingInternalActivityResult = false
        }

    /** Native Android EditText bar docked directly above the soft keyboard for Flash & egui fields. */
    private val gameField by lazy {
        NativeTextFieldBar(
            this,
            object : NativeTextFieldBar.FieldTarget {
                override fun edited(sessionId: Int, text: String, start: Int, end: Int) {
                    nativeOnGameFieldEdited(sessionId, text, start, end)
                }

                override fun enter(sessionId: Int) {
                    nativeOnGameFieldEnter(sessionId)
                }

                override fun closed(sessionId: Int) {
                    nativeOnGameFieldClosed(sessionId)
                }
            },
        )
    }

    private val openDocumentLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            awaitingInternalActivityResult = false
            val tabId = pendingTabId
            val kind = pendingKind
            val uri = if (result.resultCode == Activity.RESULT_OK) result.data?.data else null
            if (uri == null) {
                nativeOnDocumentPicked(tabId, kind, null)
                return@registerForActivityResult
            }
            thread(name = "GrimlitePick") {
                val copiedPath = try {
                    copyPickedDocument(uri).absolutePath
                } catch (e: Exception) {
                    Log.w(TAG, "Failed to copy picked document: $e")
                    null
                }
                nativeOnDocumentPicked(tabId, kind, copiedPath)
            }
        }

    private val openDocumentTreeLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            awaitingInternalActivityResult = false
            val tabId = pendingTabId
            val kind = pendingKind
            val uri = if (result.resultCode == Activity.RESULT_OK) result.data?.data else null
            if (uri == null) {
                nativeOnDocumentPicked(tabId, kind, null)
                return@registerForActivityResult
            }
            thread(name = "GrimlitePickTree") {
                val copiedDir = try {
                    copyPickedTree(uri).absolutePath
                } catch (e: Exception) {
                    Log.w(TAG, "Failed to copy picked folder: $e")
                    null
                }
                nativeOnDocumentPicked(tabId, kind, copiedDir)
            }
        }

    private val createDocumentLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            awaitingInternalActivityResult = false
            val tabId = pendingTabId
            val kind = pendingKind
            val content = pendingSaveContent
            pendingSaveContent = ""
            val uri = if (result.resultCode == Activity.RESULT_OK) result.data?.data else null
            if (uri == null) {
                nativeOnDocumentSaved(tabId, kind, null)
                return@registerForActivityResult
            }
            thread(name = "GrimliteSave") {
                val savedName = try {
                    val out = contentResolver.openOutputStream(uri, "wt")
                        ?: throw java.io.IOException("Unable to open output stream")
                    out.use { it.write(content.toByteArray(Charsets.UTF_8)) }
                    resolveDisplayName(uri) ?: "saved"
                } catch (e: Exception) {
                    Log.w(TAG, "Failed to write saved document: $e")
                    null
                }
                nativeOnDocumentSaved(tabId, kind, savedName)
            }
        }

    private val unknownSourcesLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
            awaitingInternalActivityResult = false
            val apkPath = pendingUpdateApkPath
            pendingUpdateApkPath = null
            if (apkPath == null) return@registerForActivityResult
            if (packageManager.canRequestPackageInstalls()) {
                commitApkInstallSession(apkPath)
            } else {
                nativeOnUpdateInstallResult(
                    false,
                    "Install permission was not granted. Enable 'Allow from this source' and try again.",
                )
            }
        }

    private val displayListener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(displayId: Int) {}

        override fun onDisplayRemoved(displayId: Int) {}

        override fun onDisplayChanged(displayId: Int) = reportRefreshRate()
    }

    private val powerSaveReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            reportPowerAndThermalState()
        }
    }

    private var powerSaveReceiverRegistered: Boolean = false

    private val thermalListener: Any? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        PowerManager.OnThermalStatusChangedListener { _ ->
            reportPowerAndThermalState()
        }
    } else {
        null
    }

    private fun reportPowerAndThermalState() {
        try {
            val pm = getSystemService(PowerManager::class.java)
            val batterySaver = pm?.isPowerSaveMode == true
            val batteryGameMode = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
                lastReportedGameMode == GameManager.GAME_MODE_BATTERY
            val thermalStatus = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                pm?.currentThermalStatus ?: 0
            } else {
                0
            }
            nativeSetPowerThermalState(batterySaver || batteryGameMode, thermalStatus)
        } catch (e: Exception) {
            Log.w(TAG, "Unable to report power/thermal state: $e")
        }
    }

    private fun reportRefreshRate() {
        val hz = try {
            ContextCompat.getDisplayOrDefault(this).refreshRate
        } catch (_: Exception) {
            60f
        }
        if (hz.isFinite() && hz > 0f) {
            nativeSetRefreshMillihertz((hz * 1000f).roundToInt())
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        instance = this
        isQuitting = false
        volumeControlStream = AudioManager.STREAM_MUSIC
        notifPromptedThisSession = false
        batteryPromptedThisSession = false
        awaitingInternalActivityResult = false

        window.setSoftInputMode(
            WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN or
                WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING,
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
        WindowCompat.setDecorFitsSystemWindows(window, false)
        hideSystemBars()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.decorView.setOnApplyWindowInsetsListener { view, insets ->
                val leftCutout = insets.displayCutout?.safeInsetLeft ?: 0
                nativeSetSafeLeftInset(leftCutout)
                view.onApplyWindowInsets(insets)
            }
        }

        // Move task to background on Back press instead of killing logged-in sessions / bots.
        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    moveTaskToBack(true)
                }
            },
        )

        syncAndroidGameMode()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            setAndroidGameState(isLoading = true, mode = GameState.MODE_NONE)
        }
        reportRefreshRate()
        reportPowerAndThermalState()
        (getSystemService(DISPLAY_SERVICE) as? DisplayManager)?.registerDisplayListener(
            displayListener,
            null,
        )
        try {
            ContextCompat.registerReceiver(
                this,
                powerSaveReceiver,
                IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED),
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
            powerSaveReceiverRegistered = true
        } catch (e: Exception) {
            Log.w(TAG, "Unable to register power-save receiver: $e")
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            thermalListener is PowerManager.OnThermalStatusChangedListener
        ) {
            try {
                getSystemService(PowerManager::class.java)
                    ?.addThermalStatusListener(thermalListener)
            } catch (e: Exception) {
                Log.w(TAG, "Unable to register thermal listener: $e")
            }
        }
        handleIncomingFileIntent(intent)
        verifyOfficialApkSignature()
    }

    /**
     * In official release builds (where [BuildConfig.OFFICIAL_SIGNING_SHA256] is embedded by CI),
     * verifies that this APK's signing certificate matches the official release keystore and warns
     * the user if the APK was re-signed or tampered with by a third-party rehoster.
     */
    private fun verifyOfficialApkSignature() {
        val expected = BuildConfig.OFFICIAL_SIGNING_SHA256.trim().uppercase()
        if (expected.isEmpty()) return

        val actualFingerprints = currentApkSigningSha256List()
        if (actualFingerprints.any { it.equals(expected, ignoreCase = true) }) {
            return
        }

        Log.w(
            TAG,
            "APK signing certificate mismatch! Expected=$expected Actual=$actualFingerprints",
        )
        runOnUiThread {
            if (isFinishing || isDestroyed) return@runOnUiThread
            AlertDialog.Builder(this)
                .setTitle("Unofficial or Modified Build")
                .setMessage(
                    "This APK's signing certificate does not match the official Grimlite Ri release. " +
                        "It may have been modified or repackaged by a third party.\n\n" +
                        "For your account safety, download Grimlite Ri only from the official GitHub Releases page.",
                )
                .setPositiveButton("Official Releases") { _, _ ->
                    openUrl("https://github.com/Froztt13/Grimlite-Ri/releases")
                }
                .setNegativeButton("Continue Anyway", null)
                .show()
        }
    }

    private fun currentApkSigningSha256List(): List<String> {
        return try {
            val signatures = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                val info = packageManager.getPackageInfo(
                    packageName,
                    PackageManager.GET_SIGNING_CERTIFICATES,
                )
                val signingInfo = info.signingInfo ?: return emptyList()
                if (signingInfo.hasMultipleSigners()) {
                    signingInfo.apkContentsSigners
                } else {
                    signingInfo.signingCertificateHistory
                }
            } else {
                @Suppress("DEPRECATION")
                val info = packageManager.getPackageInfo(
                    packageName,
                    PackageManager.GET_SIGNATURES,
                )
                @Suppress("DEPRECATION")
                info.signatures
            } ?: return emptyList()

            val digest = MessageDigest.getInstance("SHA-256")
            signatures.map { sig ->
                digest.reset()
                digest.digest(sig.toByteArray()).joinToString("") { "%02X".format(it) }
            }
        } catch (e: Exception) {
            Log.w(TAG, "Unable to read APK signing certificate: $e")
            emptyList()
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingFileIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        syncAndroidGameMode()
        reportPowerAndThermalState()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            setAndroidGameState(isLoading = false, mode = GameState.MODE_GAMEPLAY_INTERRUPTIBLE)
        }
        checkPermissionsAndBattery()
    }

    override fun onPause() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            setAndroidGameState(isLoading = false, mode = GameState.MODE_NONE)
        }
        super.onPause()
    }

    override fun onStop() {
        if (!awaitingInternalActivityResult && !isChangingConfigurations) {
            notifPromptedThisSession = false
            batteryPromptedThisSession = false
        }
        super.onStop()
    }

    override fun onDestroy() {
        (getSystemService(DISPLAY_SERVICE) as? DisplayManager)?.unregisterDisplayListener(
            displayListener,
        )
        if (powerSaveReceiverRegistered) {
            try {
                unregisterReceiver(powerSaveReceiver)
            } catch (_: Exception) {
            }
            powerSaveReceiverRegistered = false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            thermalListener is PowerManager.OnThermalStatusChangedListener
        ) {
            try {
                getSystemService(PowerManager::class.java)
                    ?.removeThermalStatusListener(thermalListener)
            } catch (_: Exception) {
            }
        }
        if (instance === this) {
            instance = null
        }
        super.onDestroy()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            Log.i(TAG, "MainActivity.onTrimMemory(level=$level) -> trimming GPU/shape caches")
            nativeTrimMemory(level)
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            hideSystemBars()
        }
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN &&
            gameField.shown &&
            gameField.touchedOutside(event.rawX, event.rawY)
        ) {
            gameField.close()
        }
        return super.dispatchTouchEvent(event)
    }

    /** Called from Rust (`Grimlite Engine`) when a Flash or egui text field gains focus. */
    fun showGameField(
        sessionId: Int,
        text: String,
        start: Int,
        end: Int,
        password: Boolean,
        maxChars: Int,
        hint: String,
    ) {
        runOnUiThread {
            val resolvedHint = hint.ifBlank { if (password) "Enter password" else "Type text" }
            gameField.show(sessionId, text, start, end, password, maxChars, resolvedHint)
        }
    }

    /** Called from Rust (`Grimlite Engine`) when the focused text field's contents change. */
    fun updateGameField(sessionId: Int, text: String, start: Int, end: Int) {
        runOnUiThread {
            gameField.update(sessionId, text, start, end)
        }
    }

    /** Called from Rust (`Grimlite Engine`) when the text field loses focus. */
    fun hideGameField(sessionId: Int) {
        runOnUiThread {
            gameField.hide(false, sessionId)
        }
    }

    /** Restores focus to GameActivity's SurfaceView after the native text field closes. */
    fun focusSurface() {
        mSurfaceView?.requestFocus()
    }

    private fun hideSystemBars() {
        WindowCompat.getInsetsController(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
    }

    private fun syncAndroidGameMode() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            try {
                val gm = getSystemService(GameManager::class.java)
                val mode = gm?.gameMode ?: GameManager.GAME_MODE_UNSUPPORTED
                if (mode != lastReportedGameMode) {
                    lastReportedGameMode = mode
                    val modeName = when {
                        mode == GameManager.GAME_MODE_PERFORMANCE -> "PERFORMANCE"
                        mode == GameManager.GAME_MODE_BATTERY -> "BATTERY"
                        mode == GameManager.GAME_MODE_STANDARD -> "STANDARD"
                        Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE &&
                            mode == GameManager.GAME_MODE_CUSTOM -> "CUSTOM"
                        else -> "UNSUPPORTED ($mode)"
                    }
                    Log.i(TAG, "Android Game Mode active: $modeName")
                }
            } catch (e: Exception) {
                Log.w(TAG, "Unable to query GameManager: $e")
            }
        }
    }

    private fun setAndroidGameState(isLoading: Boolean, mode: Int) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            try {
                val gm = getSystemService(GameManager::class.java)
                gm?.setGameState(GameState(isLoading, mode))
            } catch (e: Exception) {
                Log.w(TAG, "Unable to report GameState(isLoading=$isLoading, mode=$mode): $e")
            }
        }
    }

    private fun isNotificationEnabled(): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            return false
        }
        return getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() != false
    }

    /**
     * Checks on every app open (one prompt at a time, once per foreground session):
     * 1. Notification permission so the ongoing keep-alive notification is visible.
     * 2. Unrestricted battery usage (`ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`) so Doze mode
     *    never throttles game sockets or background botting while minimized or screen-off.
     */
    private fun checkPermissionsAndBattery() {
        if (awaitingInternalActivityResult) return

        if (!isNotificationEnabled() && !notifPromptedThisSession) {
            notifPromptedThisSession = true
            requestNotificationPermission()
            return
        }

        val pm = getSystemService(PowerManager::class.java)
        if (pm != null &&
            !pm.isIgnoringBatteryOptimizations(packageName) &&
            !batteryPromptedThisSession
        ) {
            batteryPromptedThisSession = true
            requestBatteryUnrestriction()
        }
    }

    private fun requestNotificationPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            val prefs = getSharedPreferences("grimlite_asked", MODE_PRIVATE)
            val askedBefore = prefs.getBoolean("post_notifications", false)
            if (!askedBefore || shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS)) {
                prefs.edit().putBoolean("post_notifications", true).apply()
                awaitingInternalActivityResult = true
                try {
                    notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                    return
                } catch (e: Exception) {
                    awaitingInternalActivityResult = false
                    Log.w(TAG, "Notification permission request failed: $e")
                }
            }
        }

        awaitingInternalActivityResult = true
        try {
            val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
                putExtra(Settings.EXTRA_APP_PACKAGE, packageName)
            }
            notificationSettingsLauncher.launch(intent)
        } catch (e: Exception) {
            Log.w(TAG, "Direct notification settings failed, falling back: $e")
            try {
                notificationSettingsLauncher.launch(
                    Intent(
                        Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                        Uri.parse("package:$packageName"),
                    ),
                )
            } catch (_: Exception) {
                awaitingInternalActivityResult = false
                checkPermissionsAndBattery()
            }
        }
    }

    private fun requestBatteryUnrestriction() {
        awaitingInternalActivityResult = true
        try {
            batteryOptimizationLauncher.launch(
                Intent(
                    Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                    Uri.parse("package:$packageName"),
                ),
            )
        } catch (e: Exception) {
            Log.w(TAG, "Direct battery optimization prompt failed, falling back: $e")
            try {
                batteryOptimizationLauncher.launch(
                    Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
                )
            } catch (_: Exception) {
                awaitingInternalActivityResult = false
            }
        }
    }

    /**
     * Called from Rust (`Grimlite Engine` thread) to open Android's system file explorer
     * (`Intent.ACTION_OPEN_DOCUMENT`). `mimeTypes` contains one MIME type per line.
     */
    fun openDocument(tabId: Long, kind: Int, mimeTypes: String) {
        val types = mimeTypes.lines().map { it.trim() }.filter { it.isNotEmpty() }
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = if (types.size == 1) types[0] else "*/*"
            if (types.size > 1) {
                putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
            }
        }
        pendingTabId = tabId
        pendingKind = kind
        runOnUiThread {
            awaitingInternalActivityResult = true
            try {
                openDocumentLauncher.launch(intent)
            } catch (e: ActivityNotFoundException) {
                awaitingInternalActivityResult = false
                Log.w(TAG, "No document picker available: $e")
                nativeOnDocumentPicked(tabId, kind, null)
            }
        }
    }

    /**
     * Called from Rust (`Grimlite Engine` thread) to open Android's system folder picker
     * (`Intent.ACTION_OPEN_DOCUMENT_TREE`).
     */
    fun openDocumentTree(tabId: Long, kind: Int) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
        pendingTabId = tabId
        pendingKind = kind
        runOnUiThread {
            awaitingInternalActivityResult = true
            try {
                openDocumentTreeLauncher.launch(intent)
            } catch (e: ActivityNotFoundException) {
                awaitingInternalActivityResult = false
                Log.w(TAG, "No folder picker available: $e")
                nativeOnDocumentPicked(tabId, kind, null)
            }
        }
    }

    /**
     * Called from Rust (`Grimlite Engine` thread) to save UTF-8 JSON / `.gbot` via Android's
     * system file saver (`Intent.ACTION_CREATE_DOCUMENT`).
     */
    fun saveDocument(
        tabId: Long,
        kind: Int,
        mimeType: String,
        fileName: String,
        content: String,
    ) {
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = mimeType
            putExtra(Intent.EXTRA_TITLE, fileName)
        }
        pendingTabId = tabId
        pendingKind = kind
        pendingSaveContent = content
        runOnUiThread {
            awaitingInternalActivityResult = true
            try {
                createDocumentLauncher.launch(intent)
            } catch (e: ActivityNotFoundException) {
                awaitingInternalActivityResult = false
                Log.w(TAG, "No document saver available: $e")
                pendingSaveContent = ""
                nativeOnDocumentSaved(tabId, kind, null)
            }
        }
    }

    /**
     * Called from Rust (`Grimlite Engine` thread) whenever background keep-alive or botting state changes.
     */
    fun updateBotService(active: Boolean, hasBots: Boolean, title: String, text: String) {
        GrimliteService.update(applicationContext, active, hasBots, title, text)
    }

    /**
     * Posts a high-priority local alert notification (disconnect, whisper, whitelisted drop, etc.).
     */
    fun postAlertNotification(title: String, text: String) {
        GrimliteService.postAlert(applicationContext, title, text)
    }

    /**
     * Performs a subtle tactile haptic tap (e.g. when pressing floating skill keys).
     */
    fun performHapticTap() {
        runOnUiThread {
            val view = mSurfaceView ?: window?.decorView ?: return@runOnUiThread
            view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        }
    }

    private fun handleIncomingFileIntent(incoming: Intent?) {
        if (incoming == null) return
        val uri: Uri? = when (incoming.action) {
            Intent.ACTION_VIEW -> incoming.data
            Intent.ACTION_SEND -> {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    incoming.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    incoming.getParcelableExtra(Intent.EXTRA_STREAM)
                }
            }
            else -> null
        }
        if (uri == null) return
        // Consume intent action so configuration changes or relaunches don't re-import the same file.
        incoming.action = Intent.ACTION_MAIN
        incoming.data = null

        thread(name = "GrimliteImportIntent") {
            val copiedPath = try {
                copyPickedDocument(uri).absolutePath
            } catch (e: Exception) {
                Log.w(TAG, "Failed to copy opened/shared file from $uri: $e")
                null
            }
            if (copiedPath != null) {
                nativeOnSharedFile(copiedPath)
            }
        }
    }

    /**
     * Opens an HTTP(S) URL in the system browser / download handler (`OutputCommand::OpenUrl`).
     */
    fun openUrl(url: String) {
        val trimmed = url.trim()
        if (!trimmed.startsWith("https://") && !trimmed.startsWith("http://")) {
            Log.w(TAG, "Ignoring non-HTTP URL: $trimmed")
            return
        }
        runOnUiThread {
            try {
                val intent = Intent(Intent.ACTION_VIEW, Uri.parse(trimmed)).apply {
                    addCategory(Intent.CATEGORY_BROWSABLE)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(intent)
            } catch (e: ActivityNotFoundException) {
                Log.w(TAG, "No activity available to open URL '$trimmed': $e")
            }
        }
    }

    /**
     * Installs a downloaded update APK in-app via Android's [PackageInstaller] session API.
     * Requests the "Install unknown apps" permission once if not yet granted, then resumes
     * automatically upon returning from system settings.
     */
    fun installApk(apkPath: String) {
        runOnUiThread {
            if (!packageManager.canRequestPackageInstalls()) {
                pendingUpdateApkPath = apkPath
                awaitingInternalActivityResult = true
                try {
                    val intent = Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:$packageName"),
                    )
                    unknownSourcesLauncher.launch(intent)
                } catch (e: Exception) {
                    awaitingInternalActivityResult = false
                    pendingUpdateApkPath = null
                    Log.w(TAG, "Unable to open unknown app sources settings: $e")
                    nativeOnUpdateInstallResult(
                        false,
                        "Unable to open 'Install unknown apps' settings: ${e.message}",
                    )
                }
                return@runOnUiThread
            }
            commitApkInstallSession(apkPath)
        }
    }

    private fun commitApkInstallSession(apkPath: String) {
        thread(name = "GrimliteApkInstall") {
            val apkFile = File(apkPath)
            if (!apkFile.isFile) {
                nativeOnUpdateInstallResult(false, "Downloaded APK file not found.")
                return@thread
            }

            var session: PackageInstaller.Session? = null
            try {
                val installer = packageManager.packageInstaller
                val params = PackageInstaller.SessionParams(
                    PackageInstaller.SessionParams.MODE_FULL_INSTALL,
                ).apply {
                    setAppPackageName(packageName)
                    setSize(apkFile.length())
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                        setRequireUserAction(
                            PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED,
                        )
                    }
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        setPackageSource(PackageInstaller.PACKAGE_SOURCE_OTHER)
                    }
                }

                val sessionId = installer.createSession(params)
                session = installer.openSession(sessionId)
                apkFile.inputStream().use { input ->
                    session.openWrite("grimlite_update.apk", 0, apkFile.length()).use { out ->
                        input.copyTo(out)
                        session.fsync(out)
                    }
                }

                val callbackIntent = Intent(this, UpdateInstallReceiver::class.java)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                        PendingIntent.FLAG_MUTABLE
                    } else {
                        0
                    }
                val pendingIntent = PendingIntent.getBroadcast(
                    this,
                    sessionId,
                    callbackIntent,
                    flags,
                )
                session.commit(pendingIntent.intentSender)
                session.close()
                session = null
            } catch (e: Exception) {
                Log.w(TAG, "Failed to commit PackageInstaller session: $e")
                try {
                    session?.abandon()
                } catch (_: Exception) {
                }
                nativeOnUpdateInstallResult(
                    false,
                    "Failed to launch Android installer: ${e.message ?: e.javaClass.simpleName}",
                )
            }
        }
    }

    /**
     * Copies text to the Android clipboard (`OutputCommand::CopyText` / Flash `System.setClipboard`).
     */
    fun copyText(text: String) {
        runOnUiThread {
            try {
                val cm = getSystemService(ClipboardManager::class.java)
                cm?.setPrimaryClip(ClipData.newPlainText("Grimlite Ri", text))
            } catch (e: Exception) {
                Log.w(TAG, "Failed to copy text to clipboard: $e")
            }
        }
    }

    /**
     * Cleanly restarts Grimlite Ri into a fresh OS process so a newly selected Graphics API
     * (Auto / Vulkan / GLES / CPU 2D) initializes without stale driver state.
     */
    fun restartApp() {
        isQuitting = true
        runOnUiThread {
            try {
                GrimliteService.update(applicationContext, false, false, "", "")
            } catch (_: Exception) {
            }
            try {
                RestartActivity.trigger(this)
            } catch (e: Exception) {
                Log.w(TAG, "Failed to launch RestartActivity: $e")
            }
        }
    }

    /**
     * Reads plain text from the Android clipboard for Flash / egui paste integration.
     */
    fun readClipboardText(): String {
        return try {
            val cm = getSystemService(ClipboardManager::class.java) ?: return ""
            val clip = cm.primaryClip ?: return ""
            if (clip.itemCount <= 0) return ""
            clip.getItemAt(0)?.coerceToText(this)?.toString() ?: ""
        } catch (e: Exception) {
            Log.w(TAG, "Failed to read text from clipboard: $e")
            ""
        }
    }

    private fun sanitizeFileName(raw: String?): String? {
        return raw
            ?.replace(Regex("[/\\\\:*?\"<>|\\u0000]"), "_")
            ?.trim()
            ?.takeIf { it.isNotEmpty() && it != "." && it != ".." }
    }

    private fun resolveDisplayName(uri: Uri): String? {
        val queried = contentResolver
            .query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getString(0) else null
            }
            ?: uri.lastPathSegment?.substringAfterLast('/')
        return sanitizeFileName(queried)
    }

    private fun copyPickedDocument(uri: Uri): File {
        val dir = File(cacheDir, "picked/${System.nanoTime()}").apply { mkdirs() }
        val file = File(dir, resolveDisplayName(uri) ?: "picked_file")
        val input = contentResolver.openInputStream(uri)
            ?: throw java.io.IOException("Unable to open input stream for $uri")
        input.use { src -> file.outputStream().use { dst -> src.copyTo(dst) } }
        return file
    }

    private fun copyPickedTree(treeUri: Uri): File {
        val rootDir = File(cacheDir, "picked_tree/${System.nanoTime()}").apply { mkdirs() }
        val rootDocId = DocumentsContract.getTreeDocumentId(treeUri)
        copyTreeChildren(treeUri, rootDocId, rootDir)
        return rootDir
    }

    private fun copyTreeChildren(treeUri: Uri, parentDocId: String, destDir: File) {
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        )
        contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
            val idIdx = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
            val nameIdx = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
            val mimeIdx = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_MIME_TYPE)
            while (cursor.moveToNext()) {
                if (idIdx < 0 || nameIdx < 0 || mimeIdx < 0) continue
                val docId = cursor.getString(idIdx) ?: continue
                val safeName = sanitizeFileName(cursor.getString(nameIdx)) ?: continue
                val mime = cursor.getString(mimeIdx)
                if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                    val subDir = File(destDir, safeName).apply { mkdirs() }
                    copyTreeChildren(treeUri, docId, subDir)
                } else {
                    val lower = safeName.lowercase()
                    if (!lower.endsWith(".gbot") && !lower.endsWith(".json")) continue
                    val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
                    val outFile = File(destDir, safeName)
                    contentResolver.openInputStream(docUri)?.use { src ->
                        outFile.outputStream().use { dst -> src.copyTo(dst) }
                    }
                }
            }
        }
    }

    companion object {
        private const val TAG = "GrimliteRi"

        @Volatile
        private var instance: MainActivity? = null

        @Volatile
        var isQuitting: Boolean = false
            private set

        init {
            System.loadLibrary("grimlite_android")
        }

        fun markQuitting() {
            isQuitting = true
        }

        fun quitApp() {
            isQuitting = true
            val act = instance ?: return
            act.runOnUiThread {
                act.finishAndRemoveTask()
            }
        }

        @JvmStatic
        external fun nativeOnDocumentPicked(tabId: Long, kind: Int, path: String?)

        @JvmStatic
        external fun nativeOnDocumentSaved(tabId: Long, kind: Int, name: String?)

        @JvmStatic
        external fun nativeStopAllBots(): Boolean

        @JvmStatic
        external fun nativeTrimMemory(level: Int)

        @JvmStatic
        external fun nativeOnGameFieldEdited(sessionId: Int, text: String, start: Int, end: Int)

        @JvmStatic
        external fun nativeOnGameFieldEnter(sessionId: Int)

        @JvmStatic
        external fun nativeOnGameFieldClosed(sessionId: Int)

        @JvmStatic
        external fun nativeOnSharedFile(path: String)

        @JvmStatic
        external fun nativeSetSafeLeftInset(leftPx: Int)

        fun launchInstallerConfirm(context: Context, confirmIntent: Intent) {
            val act = instance
            if (act != null && !act.isFinishing && !act.isDestroyed) {
                act.runOnUiThread {
                    try {
                        act.startActivity(confirmIntent)
                    } catch (e: Exception) {
                        Log.w(TAG, "Failed to launch installer confirmation dialog: $e")
                        nativeOnUpdateInstallResult(
                            false,
                            "Unable to open Android update prompt: ${e.message}",
                        )
                    }
                }
            } else {
                try {
                    confirmIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    context.startActivity(confirmIntent)
                } catch (e: Exception) {
                    Log.w(TAG, "Failed to launch installer confirmation dialog from receiver: $e")
                    nativeOnUpdateInstallResult(
                        false,
                        "Unable to open Android update prompt: ${e.message}",
                    )
                }
            }
        }

        @JvmStatic
        external fun nativeOnUpdateInstallResult(success: Boolean, errorMessage: String?)

        @JvmStatic
        external fun nativeSetRefreshMillihertz(millihertz: Int)

        @JvmStatic
        external fun nativeSetPowerThermalState(powerSave: Boolean, thermalStatus: Int)
    }
}
