package io.github.multix0.orion_dive.system;

import android.Manifest;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.WindowManager;
import io.flutter.embedding.engine.plugins.FlutterPlugin;
import io.flutter.embedding.engine.plugins.activity.ActivityAware;
import io.flutter.embedding.engine.plugins.activity.ActivityPluginBinding;
import io.flutter.plugin.common.MethodCall;
import io.flutter.plugin.common.MethodChannel;
import io.flutter.plugin.common.PluginRegistry;

/** Asks for the microphone, opens the page of the accessibility services and keeps the screen on. Knows what the phone is called. */
public final class SystemPlugin implements FlutterPlugin, ActivityAware, MethodChannel.MethodCallHandler, PluginRegistry.RequestPermissionsResultListener {
    private static final int MICROPHONE = 0x0d17;
    private MethodChannel channel;
    private Context application;
    private ActivityPluginBinding activity;
    private MethodChannel.Result waiting;
    private long asked;

    @Override
    public void onAttachedToEngine(FlutterPluginBinding binding) {
        application = binding.getApplicationContext();
        Native.load(application);
        channel = new MethodChannel(binding.getBinaryMessenger(), "orion_dive/system");
        channel.setMethodCallHandler(this);
    }

    @Override
    public void onDetachedFromEngine(FlutterPluginBinding binding) {
        channel.setMethodCallHandler(null);
    }

    @Override
    public void onMethodCall(MethodCall call, MethodChannel.Result result) {
        if (call.method.equals("name")) {
            String name = Settings.Global.getString(application.getContentResolver(), Settings.Global.DEVICE_NAME);
            result.success(name == null || name.trim().isEmpty() ? Build.MODEL : name.trim());
            return;
        }
        if (call.method.equals("hears")) {
            result.success(allowed(application));
            return;
        }
        Activity a = activity == null ? null : activity.getActivity();
        if (a == null) {
            result.success(false);
            return;
        }
        switch (call.method) {
            case "microphone":
                microphone(a, result);
                break;
            case "accessibility":
                result.success(open(a, new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)));
                break;
            case "awake":
                if (Boolean.TRUE.equals(call.arguments)) a.getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                else a.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                result.success(true);
                break;
            default:
                result.notImplemented();
        }
    }

    private static boolean allowed(Context c) {
        return c.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }

    private void microphone(Activity a, MethodChannel.Result result) {
        if (allowed(a)) {
            result.success(true);
            return;
        }
        if (waiting != null) waiting.success(false);
        waiting = result;
        asked = SystemClock.elapsedRealtime();
        a.requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, MICROPHONE);
    }

    @Override
    public boolean onRequestPermissionsResult(int code, String[] names, int[] answers) {
        if (code != MICROPHONE) return false;
        boolean yes = answers.length > 0 && answers[0] == PackageManager.PERMISSION_GRANTED;
        // After two refusals Android answers by itself without showing anything. Then only its own page can change that.
        if (!yes && activity != null && SystemClock.elapsedRealtime() - asked < 400) {
            Activity a = activity.getActivity();
            open(a, new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", a.getPackageName(), null)));
        }
        if (waiting != null) waiting.success(yes);
        waiting = null;
        return true;
    }

    private static boolean open(Activity a, Intent page) {
        try {
            a.startActivity(page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            return true;
        } catch (ActivityNotFoundException e) {
            return false;
        }
    }

    @Override
    public void onAttachedToActivity(ActivityPluginBinding binding) {
        activity = binding;
        binding.addRequestPermissionsResultListener(this);
    }

    @Override
    public void onDetachedFromActivity() {
        if (activity != null) activity.removeRequestPermissionsResultListener(this);
        activity = null;
        if (waiting != null) waiting.success(false);
        waiting = null;
    }

    @Override
    public void onReattachedToActivityForConfigChanges(ActivityPluginBinding binding) {
        onAttachedToActivity(binding);
    }

    @Override
    public void onDetachedFromActivityForConfigChanges() {
        // The question stays on the screen while the activity is made again.
        if (activity != null) activity.removeRequestPermissionsResultListener(this);
        activity = null;
    }
}
